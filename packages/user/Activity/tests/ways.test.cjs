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

test("JSON is set out over lines with no number read: twenty digits leave as they came, text keeps its brackets", () => {
    assert.equal(ways.setOut('{"to":"bob","amount":{"value":18446744073709551615},"memo":"a {b}, [c]: \\"d\\""}'), '{\n  "to": "bob",\n  "amount": {\n    "value": 18446744073709551615\n  },\n  "memo": "a {b}, [c]: \\"d\\""\n}');
    assert.equal(ways.setOut('{"list":[1,2,[]],"none":{},"t":true}'), '{\n  "list": [\n    1,\n    2,\n    []\n  ],\n  "none": {},\n  "t": true\n}');
    assert.equal(ways.setOut('{ "a" : 1 ,\n "b" : [ ] }'), '{\n  "a": 1,\n  "b": []\n}');
    assert.equal(ways.setOut("{}"), "{}");
    // What is not JSON's is given back as it is, never mended.
    for (const text of ['{"a":1', '{"a":"b}', '"a"}', "]"]) assert.equal(ways.setOut(text), text, text);
});

test("an action's arguments: JSON only as the reader read it, else the bytes with the reason, else why there are none", () => {
    const sent = row({ size: 300 });
    const act = (more) => Object.assign({ sender: "alice", service: "tokens", method: "credit", size: 2 }, more || {});
    assert.deepEqual(ways.argumentsOf(sent, act({ data: "0a00" }), { read: true, json: '{"to":"bob"}' }), { json: '{\n  "to": "bob"\n}', note: "as the service's schema reads them today" });
    // Not read: the bytes as they are and the reader's reason; never a JSON.
    for (const why of ["The service publishes no schema, so its arguments cannot be read.", 'The service\'s schema has no action "credit".', 'The arguments do not read as the schema\'s "credit": too short']) {
        assert.deepEqual(ways.argumentsOf(sent, act({ data: "0a00" }), { read: false, why }), { hex: "0a00", why });
    }
    assert.deepEqual(ways.argumentsOf(sent, act({ data: "0a00" }), undefined), { hex: "0a00", why: "The service's schema is being read." });
    assert.deepEqual(ways.argumentsOf(sent, act({ data: "" }), { read: true, json: "{}" }), { json: "{}", note: "as the service's schema reads them today" });
    // A reading that does not say `read: true` is not one, whatever else it carries.
    assert.equal(ways.argumentsOf(sent, act({ data: "0a00" }), { json: '{"to":"bob"}' }).json, undefined);
    // A LARGE ARGUMENT OF A TRANSACTION TOO LARGE TO BE KEPT WHOLE: its size and its hash, and no reading of it.
    const hash = "ab".repeat(32);
    assert.deepEqual(ways.argumentsOf(row({ size: 1340112, pruned: true }), act({ size: 1339800, pruned: { size: 1339800, hash } }), { read: true, json: '{"x":1}' }), { why: "The large part was not kept on this device: 1,339,800 bytes. Their SHA-256:", hash });
    // (What was kept is shown, hash beside it or not: the bytes are what is read.)
    assert.equal(ways.argumentsOf(sent, act({ data: "0a00", pruned: { size: 2, hash } }), { read: true, json: "{}" }).json, "{}");
    // A pruned part with no hash says nothing of a hash.
    assert.deepEqual(ways.argumentsOf(sent, act({ pruned: { size: 9, hash: "" } }), undefined), { why: "Not shown: the bytes were not kept on this device." });
    // No bytes and no hash (a row from before either was kept), or bytes that are no transaction.
    assert.deepEqual(ways.argumentsOf(sent, act(), { read: true, json: "{}" }), { why: "Not shown: the bytes were not kept on this device." });
    assert.deepEqual(ways.argumentsOf(row({ size: 40, unread: "the bytes are not a signed transaction" }), act(), undefined), { why: "Not shown: the bytes could not be read." });
    assert.deepEqual(ways.argumentsOf(sent, undefined, undefined), { why: "Not shown: the bytes were not kept on this device." });
});

test("a row that holds only the pruned form says so; a whole one, and one from before, say nothing", () => {
    assert.equal(ways.keptOf(row({ pruned: true })), "the pruned form: large arguments as their size and hash");
    for (const other of [{}, { pruned: false }, { pruned: "yes" }, { pruned: 1 }]) assert.equal(ways.keptOf(row(other)), "", JSON.stringify(other));
    // The write-up says what is kept as the supervisor keeps it.
    assert.ok(readFileSync(join(__dirname, "../site/js/app.js"), "utf8").includes("A transaction of up to 1 MiB is written down whole."));
});

const inBlock = (more) => row(Object.assign({ state: "in-block", answer: { at: NOW, status: 200, block: { number: 4812, id: "ab" } } }, more || {}));
const BILL = { cpuNs: "1234567", netBytes: "312", diskAdded: "2048", diskRemoved: "0", cost: "4100" };

test("the bill, one and one: the figures the supervisor filed, as whole numbers", () => {
    assert.deepEqual(ways.billOf(inBlock({ billed: BILL })), { key: "billed", lines: [["CPU", "1.235 ms"], ["Disk", "+2,048 bytes"], ["Network", "312 bytes"], ["Fuel", "4,100"]] });
    const lines = (more) => Object.fromEntries(ways.billOf(inBlock({ billed: Object.assign({}, BILL, more) })).lines);
    assert.equal(lines({ cpuNs: "812" }).CPU, "812 ns");
    assert.equal(lines({ cpuNs: "999" }).CPU, "999 ns");
    assert.equal(lines({ cpuNs: "1000" }).CPU, "0.001 ms");
    assert.equal(lines({ cpuNs: "1499" }).CPU, "0.001 ms");
    assert.equal(lines({ cpuNs: "1500" }).CPU, "0.002 ms");
    assert.equal(lines({ cpuNs: "2000000000" }).CPU, "2,000.000 ms");
    assert.equal(lines({ diskAdded: "0", diskRemoved: "0" }).Disk, "none");
    assert.equal(lines({ diskAdded: "1", diskRemoved: "512" }).Disk, "+1 byte, -512 bytes");
    assert.equal(lines({ diskAdded: "0", diskRemoved: "1" }).Disk, "-1 byte");
    assert.equal(lines({ netBytes: "1" }).Network, "1 byte");
    // More was given back for freed bytes than was charged: said, not shown as a cost below nought.
    assert.equal(lines({ cost: "-250" }).Fuel, "250 given back");
    assert.equal(lines({ cost: "0" }).Fuel, "0");
    // Above 2^53: every digit.
    assert.equal(lines({ cost: "18446744073709551615" }).Fuel, "18,446,744,073,709,551,615");
});

test("the bill, more than one in the block: nothing is put on the row but that they were not told apart", () => {
    assert.deepEqual(ways.billOf(inBlock({ billShared: { bills: 2, sent: 2 } })), { key: "shared", sentence: "Billed with 1 other of this account in this block: not told apart." });
    assert.equal(ways.billOf(inBlock({ billShared: { bills: 3, sent: 1 } })).sentence, "Billed with 2 others of this account in this block: not told apart.");
    assert.equal(ways.billOf(inBlock({ billShared: { bills: 1, sent: 4 } })).sentence, "Billed with 3 others of this account in this block: not told apart.");
    // Figures beside it are not shown: the row says only that it was shared.
    assert.equal(ways.billOf(inBlock({ billed: BILL, billShared: { bills: 2, sent: 1 } })).key, "shared");
});

test("the bill, none heard: said, never nought; and no block, no bill to speak of", () => {
    assert.deepEqual(ways.billOf(inBlock()), { key: "none", sentence: "Not heard on this device." });
    assert.deepEqual(ways.billOf(inBlock({ billShared: { bills: 1, sent: 1 } })), { key: "none", sentence: "Not heard on this device." });
    // A figure that is missing or is not a whole number is not nought.
    for (const bad of [{ cpuNs: undefined }, { cpuNs: "1.5" }, { diskAdded: "" }, { netBytes: "-1" }, { cost: "four" }, { diskRemoved: null }, { cpuNs: "-3" }])
        assert.deepEqual(ways.billOf(inBlock({ billed: Object.assign({}, BILL, bad) })), { key: "none", sentence: "Not heard on this device." }, JSON.stringify(bad));
    // A row the network named no block for has no bill line at all, filed figures or not.
    assert.equal(ways.billOf(row({ state: "sent" })), null);
    assert.equal(ways.billOf(row({ state: "accepted", answer: { at: NOW, status: 200 }, billed: BILL })), null);
    // Refused in its block: the block is named, and it may have been billed.
    assert.equal(ways.billOf(row({ state: "not-in", answer: { at: NOW, status: 200, outcome: "failed", block: { number: 9, id: "cd" } }, billed: BILL })).key, "billed");
});

test("a size is never rounded up into the next unit, and one byte is a byte", () => {
    for (const [bytes, said] of [[0, "0 bytes"], [1, "1 byte"], [1023, "1023 bytes"], [1024, "1.0 KiB"], [1535, "1.4 KiB"], [1024 ** 2 - 1, "1023.9 KiB"], [1024 ** 2, "1.0 MiB"], [13002547, "12.4 MiB"], [1024 ** 3 - 1, "1023.9 MiB"], [1024 ** 3, "1.00 GiB"], [1342177280, "1.25 GiB"], [-5, "0 bytes"], ["812", "812 bytes"], [undefined, "0 bytes"]])
        assert.equal(ways.sizeOf(bytes), said, String(bytes));
});

const SPACE = { bytes: 13002547, whole: 1180, pruned: 3, remembered: 9412, oldest: NOW - 61 * 24 * 3600 * 1000, keepDays: 0, quota: 256 * 1024 ** 2, kept: false };

test("what this device holds: the space against the quota, how many at each depth, the oldest", () => {
    const said = ways.spaceOf(SPACE, NOW);
    assert.equal(said.line, "12.4 MiB kept on this device");
    assert.equal(said.used, "12.4 MiB of 256.0 MiB");
    assert.equal(said.share, 13002547 / (256 * 1024 ** 2));
    assert.deepEqual(said.lines, [["Whole", "1,180"], ["Pruned", "3"], ["Hash and date only", "9,412"], ["Oldest", ways.timeOf(SPACE.oldest, NOW)], ["This browser", "may clear this storage when it is short of space"]]);
    // No quota: no share and no "of"; the installed app says the storage is kept.
    const free = ways.spaceOf(Object.assign({}, SPACE, { quota: 0, kept: true }), NOW);
    assert.equal(free.used, "12.4 MiB");
    assert.equal(free.share, null);
    assert.deepEqual(free.lines[4], ["This browser", "keeps this storage"]);
    // Three answers, not two: a browser that does not say is never drawn as one that may clear.
    for (const unknown of [undefined, null, "not known", 0, 1, "true"]) assert.deepEqual(ways.spaceOf(Object.assign({}, SPACE, { kept: unknown }), NOW).lines[4], ["This browser", "does not say whether it keeps this storage"], String(unknown));
    // Over the quota (a setting made smaller, not yet acted on) is a full bar, not a longer one.
    assert.equal(ways.spaceOf(Object.assign({}, SPACE, { quota: 1024 }), NOW).share, 1);
    // Nothing held beyond hash and date: no oldest, whatever the figure says.
    assert.deepEqual(ways.spaceOf(Object.assign({}, SPACE, { whole: 0, pruned: 0 }), NOW).lines[3], ["Oldest", "none"]);
    assert.deepEqual(ways.spaceOf(Object.assign({}, SPACE, { oldest: 0 }), NOW).lines[3], ["Oldest", "none"]);
    // Only pruned ones are held: they have an oldest.
    assert.notEqual(ways.spaceOf(Object.assign({}, SPACE, { whole: 0 }), NOW).lines[3][1], "none");
});

test("in a browser tab the page warns that its records may be lost and names the way out; on the dock's word alone", () => {
    assert.deepEqual(ways.warningOf("web"), { sentence: "In a browser tab, your history may be lost.", more: "Install the app or run a full node to keep it.", press: "Ways to keep it" });
    // The installed app, the desktop app's two levels, and a dock that does not say: nothing.
    for (const level of ["installed", "light", "full", undefined, null, "", "Web", true]) assert.equal(ways.warningOf(level), null, String(level));
    // The dock's hello: one of Home's four words, or nothing; never a guess from anything else in it.
    for (const level of ["web", "installed", "light", "full"]) assert.equal(ways.levelOf({ account: "alice", supervisor: true, level }), level);
    for (const hello of [null, undefined, {}, { level: "tab" }, { level: "" }, { level: true }, { level: ["web"] }, { standalone: false }, { kept: false }]) assert.equal(ways.levelOf(hello), undefined, JSON.stringify(hello));
    // Said on the screen of what this page keeps, and on no other (Home says it once for every app).
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    assert.equal((page.match(/warning\(\),/g) || []).length, 1);
    assert.match(page, /el\("h1", \{ text: "Kept on this device" \}\), tip\("space"\)\]\),\n\s+warning\(\),/);
});

test("the choices: the list, and a setting that is not on it is shown as itself", () => {
    assert.deepEqual(ways.keepChoices(0), [[30, "30 days"], [90, "90 days"], [365, "1 year"], [0, "Always"]]);
    assert.deepEqual(ways.keepChoices(90), ways.KEEP_CHOICES);
    assert.deepEqual(ways.keepChoices(7).slice(-1), [[7, "7 days"]]);
    assert.deepEqual(ways.keepChoices(1).slice(-1), [[1, "1 day"]]);
    assert.deepEqual(ways.keepChoices(1200).slice(-1), [[1200, "1,200 days"]]);
    assert.deepEqual(ways.quotaChoices(0), [[64 * 1024 ** 2, "64 MiB"], [256 * 1024 ** 2, "256 MiB"], [1024 ** 3, "1 GiB"], [0, "No limit"]]);
    assert.deepEqual(ways.quotaChoices(512 * 1024 ** 2).slice(-1), [[512 * 1024 ** 2, "512.0 MiB"]]);
    assert.equal(ways.quotaChoices(64 * 1024 ** 2).length, 4);
});

test("a change of the settings: only one that can remove is put to the person, and no limit never removes", () => {
    const from = (keepDays, quota) => Object.assign({}, SPACE, { keepDays, quota });
    const M = 1024 ** 2;
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 90, 256 * M), { same: true, removes: false, sentence: "" });
    const removes = { same: false, removes: true, sentence: "This can remove records. Home asks you first. The hash and date of each stay." };
    const keeps = { same: false, removes: false, sentence: "Nothing is removed by this." };
    // A shorter time, a smaller quota, a limit where there was none: each can remove.
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 30, 256 * M), removes);
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 90, 64 * M), removes);
    assert.deepEqual(ways.changeOf(from(0, 256 * M), 365, 256 * M), removes);
    assert.deepEqual(ways.changeOf(from(90, 0), 90, 1024 * M), removes);
    // One of the two keeps more and the other less: it can remove.
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 365, 64 * M), removes);
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 30, 0), removes);
    // A longer time, a larger quota, no limit: nothing is removed.
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 365, 256 * M), keeps);
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 0, 256 * M), keeps);
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 90, 1024 * M), keeps);
    assert.deepEqual(ways.changeOf(from(90, 256 * M), 0, 0), keeps);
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
    // "The newest 5,000 rows are kept.": what the supervisor keeps.
    const kept = readFileSync(join(__dirname, "../../Supervisor/ui/src/host/signed-rows.ts"), "utf8");
    const most = Number((kept.match(/export const MOST_ROWS = (\d+);/) || [])[1]);
    assert.ok(most > 0);
    assert.ok(page.includes(`The newest ${ways.count(most)} rows are kept.`));
});

// THE DATA LAYER, run as the page runs it, with a library that records what was asked.
const layer = readFileSync(join(__dirname, "../site/js/data.js"), "utf8");
const run = async ({ top = false, hello = { account: "alice", supervisor: true }, answer, improve } = {}) => {
    const asked = [];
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
        clientPlugin: () => {
            ++made.plugin;
            return {
                signedLog: (account, query) => {
                    asked.push([account, query]);
                    return answer ? answer(query) : Promise.resolve({ rows: [], more: false });
                },
            };
        },
    };
    const context = vm.createContext({ window, __library: library, Event: class { constructor(type) { this.type = type; } }, Promise, Object, Error });
    const source = layer.replace(/^import (\{[^}]+\}) from "\/common\/common-lib\.js";$/m, "const $1 = __library;");
    assert.notEqual(source, layer, "the layer imports the network's library, and nothing else");
    assert.equal((layer.match(/^import /gm) || []).length, 1);
    vm.runInContext(`(() => {${source}\n})()`, context);
    return { data: window.ActivityData, asked, made };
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
    assert.deepEqual(plain(asked), [["alice", { limit: 50 }], ["alice", { limit: 50, before: 1234 }], ["alice", { at: 5, name: "ab" }]]);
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
    // The page: the first reading, a reading again and a return to the page say no press; one button does.
    const page = readFileSync(join(__dirname, "../site/js/app.js"), "utf8");
    assert.deepEqual([...page.matchAll(/\bload\((false|true)(, true)?\)/g)].map((m) => m[0]).sort(), ["load(false)", "load(false)", "load(false)", "load(false, true)", "load(true)"]);
    assert.match(page, /text: loading \? "Asking…" : "Ask me again", disabled: loading, onclick: \(\) => load\(false, true\)/);
    // And one row is never asked for with a press.
    assert.ok(!/row: \(at, name\) => read\(\{[^}]*ask/.test(layer));
});

test("how the dock runs is its hello's word, and the way out is the dock's own call where it has one", async () => {
    const tab = await run({ hello: { account: "alice", supervisor: true, level: "web" } });
    assert.equal(await tab.data.level(), "web");
    assert.equal(tab.data.improve, undefined, "a dock with no such call offers no press");
    assert.equal(await (await run({ hello: { account: "alice", supervisor: true, level: "installed" } })).data.level(), "installed");
    // A dock that does not say, or says another word: undefined, never a guess.
    assert.equal(await (await run()).data.level(), undefined);
    assert.equal(await (await run({ hello: { account: "alice", supervisor: true, level: "tab" } })).data.level(), undefined);
    // Not signed in: the level is still the dock's to say (the warning is of this device, not of an account).
    assert.equal(await (await run({ hello: { account: null, supervisor: true, level: "web" } })).data.level(), "web");
    // The dock's call, asked once per press and with nothing of this page's.
    const calls = [];
    const withCall = await run({ hello: { account: "alice", supervisor: true, level: "web" }, improve: (...args) => calls.push(args) });
    assert.equal(typeof withCall.data.improve, "function");
    assert.equal(withCall.data.improve(), undefined);
    assert.deepEqual(plain(calls), [[]]);
    assert.deepEqual(withCall.asked, [], "nothing is read for it");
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
