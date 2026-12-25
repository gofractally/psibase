// The model against a fake plugin: what is read, when it is read again,
// what each command sends the plugin (a unit by its code, an amount as the
// digits of its whole steps), and that names and pictures never hold the
// people back.
import assert from "node:assert/strict";
import { test } from "node:test";

import { Model, type Once } from "./model";
import { BTC, FakePlugin, HOUR, INVITE_SHOWN_TO_YOU, JPY, PSI, RETURNED, SHOWN_BY_YOU, SHOWN_TO_YOU, UNITS, USD, entry, settle, tie } from "./test/fake-plugin";

/** A device where Profiles answered this account's Favor before, and what it is told to remember since. */
const answeredBefore = () => {
    const said: boolean[] = [];
    return { get: () => true, set: (_user: string, answered: boolean) => void said.push(answered), said };
};
/** A device that remembers what it is told, from nothing. */
const device = () => {
    const kept = new Map<string, boolean>();
    return { get: (user: string) => kept.get(user) === true, set: (user: string, answered: boolean) => void kept.set(user, answered), kept };
};

const invited = () => {
    const plugin = new FakePlugin();
    // 200 PSI: 2000000 steps of a unit of four places.
    plugin.ties = [tie("inviter", PSI, { shown_to_you: 2000000, they_extend: 2000000, can_flow_to_them: 2000000 })];
    plugin.entries = [entry(1, INVITE_SHOWN_TO_YOU, "inviter")];
    plugin.people = { inviter: { account: "inviter", display_name: "Ina Viter", avatar: "/avatar/inviter" } };
    return plugin;
};

test("it opens on every tie in every denomination, with one reading each", async () => {
    const plugin = invited();
    plugin.ties.push(tie("inviter", HOUR, { you_extend: 300 }), tie("bob", USD));
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const s = model.get();
    assert.equal(s.user, "newcomer");
    // Each tie names its unit by the code the plugin gave, and carries the letters and places the plugin's units have for it.
    assert.deepEqual(s.ties!.map((t) => `${t.peer}/${t.unit}/${t.letters}/${t.places}`), ["inviter/1002/PSI/4", "inviter/1003/HOUR/2", "bob/840/USD/2"]);
    assert.deepEqual([s.ties![0].shown_to_you, s.ties![1].you_extend, s.ties![2].you_extend], [2000000n, 300n, 0n]);
    assert.deepEqual([s.history.rows[0].kind, s.history.rows[0].id, s.history.rows[0].amount, s.history.rows[0].letters], [INVITE_SHOWN_TO_YOU, 1n, 2000000n, "PSI"]);
    assert.equal(s.settings!.routing_ready, true);
    // No call names a denomination to choose: people are asked for whole.
    assert.deepEqual(plugin.calls.filter((c) => c.method === "people").map((c) => Object.keys(c.args as object)), [["page"]]);
    stop();
});

test("the plugin's units are asked for once: not again with a reading, a command or another account", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    // Before anything is read there are none.
    assert.deepEqual(model.get().units, []);
    const stop = model.start();
    await settle();
    assert.deepEqual(plugin.sent("units"), [{}]);
    assert.deepEqual(model.get().units, UNITS);
    assert.deepEqual(model.unit(HOUR), { unit: 1003, letters: "HOUR", places: 2 });
    assert.deepEqual(model.unit(JPY), { unit: 392, letters: "JPY", places: 0 });
    plugin.emitChanged();
    await settle();
    await model.refresh();
    await model.extend("inviter", PSI, 10000n, 0, true);
    plugin.become("other");
    // (They are not an account's: the next account's blank page has them already.)
    assert.deepEqual(model.get().units, UNITS);
    await settle();
    assert.equal(model.get().user, "other");
    assert.ok(plugin.count("people") >= 4);
    assert.equal(plugin.count("units"), 1);
    stop();
});

test("where the units cannot be read nothing is shown but why; the next reading asks for them again", async () => {
    const plugin = invited();
    plugin.unitsDoes = "refuse";
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    // No tie is shown without what its figures are written with.
    assert.equal(model.get().ties, null);
    assert.deepEqual(model.get().units, []);
    assert.equal(model.get().failure, "unavailable: Favor's plugin did not answer.");
    plugin.unitsDoes = "answer";
    await model.refresh();
    assert.equal(plugin.count("units"), 2);
    assert.equal(model.get().failure, "");
    assert.deepEqual(model.get().units, UNITS);
    assert.equal(model.get().ties![0].letters, "PSI");
    // Read once now, they are not asked for again.
    await model.refresh();
    assert.equal(plugin.count("units"), 2);
    stop();
});

test("an amount is held exactly, whether the plugin gave a bare number or digits beyond what a number holds", async () => {
    const plugin = new FakePlugin();
    plugin.ties = [
        // The same amount as a number and as its digits.
        tie("amy", USD, { shown_by_you: 1950, you_extend: "1950" }),
        // More than 2^53 - 1: a number would not hold the last digit.
        tie("bob", BTC, { can_flow_to_you: "18000000000000001", can_flow_to_them: "9007199254740993" }),
    ];
    plugin.entries = [entry(2, SHOWN_BY_YOU, "amy", { unit: USD, amount: "1950" }), entry(1, SHOWN_TO_YOU, "bob", { unit: BTC, amount: 9000000000000000 })];
    plugin.made = [{ hash: "9F".repeat(32), unit: JPY, amount: "9000000000000000", expires_at: 1796864400, from: "", secret: null }];
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const [amy, bob] = model.get().ties!;
    assert.deepEqual([amy.shown_by_you, amy.you_extend], [1950n, 1950n]);
    assert.deepEqual([bob.can_flow_to_you, bob.can_flow_to_them], [18000000000000001n, 9007199254740993n]);
    assert.deepEqual(model.get().history.rows.map((e) => [e.id, e.amount, e.letters, e.places]), [[2n, 1950n, "USD", 2], [1n, 9000000000000000n, "BTC", 8]]);
    assert.deepEqual(model.get().requests.rows.map((r) => [r.amount, r.letters, r.places, r.hash, r.secret]), [[9000000000000000n, "JPY", 0, "9f".repeat(32), null]]);
    stop();
});

test("a unit the plugin's units do not have is still shown, by its number", async () => {
    const plugin = new FakePlugin();
    plugin.ties = [tie("bob", 9999, { you_extend: 5 })];
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    assert.deepEqual([model.get().ties![0].unit, model.get().ties![0].letters, model.get().ties![0].places, model.get().ties![0].you_extend], [9999, "#9999", 0, 5n]);
    stop();
});

test("people are shown before Profiles answers; one batched call fills the names in", async () => {
    const plugin = invited();
    plugin.profilesDoes = "hold";
    const model = new Model(plugin, answeredBefore());
    const stop = model.start();
    await settle();
    // The question is out and nobody has decided: the people are there all the same.
    assert.equal(model.get().ties!.length, 1);
    assert.deepEqual(model.get().known, {});
    assert.equal(model.get().profiles.state, "asking");
    // A reading meanwhile (an event) asks Profiles nothing more.
    plugin.emitChanged();
    await settle();
    assert.equal(plugin.count("profiles"), 1);
    plugin.release();
    await settle();
    assert.equal(model.get().known.inviter.display_name, "Ina Viter");
    assert.equal(model.get().profiles.state, "shown");
    assert.deepEqual(plugin.calls.find((c) => c.method === "profiles")!.args, { accounts: ["inviter"] });
    stop();
});

test("OPENING ASKS PROFILES NOTHING on a device where it never answered: the names are offered, and the person's press is what asks", async () => {
    const plugin = invited();
    const here = device();
    const model = new Model(plugin, here);
    const stop = model.start();
    await settle();
    // The people are there, by account; nothing went to Profiles (whose plugin would put its question to the person).
    assert.equal(model.get().ties!.length, 1);
    assert.equal(plugin.count("profiles"), 0);
    assert.equal(model.get().profiles.state, "offer");
    // Readings nobody asked for (events) ask nothing either.
    for (let i = 0; i < 3; i++) {
        plugin.emitChanged();
        await settle();
    }
    assert.equal(plugin.count("profiles"), 0);
    // The press: one call, the names come, and the device remembers.
    model.showProfiles();
    await settle();
    assert.equal(plugin.count("profiles"), 1);
    assert.equal(model.get().known.inviter.display_name, "Ina Viter");
    assert.equal(here.kept.get("newcomer"), true);
    stop();
    // The next opening on this device reads them at once: there is nothing left to ask the person.
    const next = new FakePlugin();
    next.ties = plugin.ties;
    next.people = plugin.people;
    const again = new Model(next, here);
    const stopAgain = again.start();
    await settle();
    assert.equal(next.count("profiles"), 1);
    assert.equal(again.get().profiles.state, "shown");
    stopAgain();
});

test("a no forgets what the device remembered: the opening after it asks nothing by itself", async () => {
    const plugin = invited();
    plugin.profilesDoes = "refuse";
    const here = device();
    here.kept.set("newcomer", true);
    const model = new Model(plugin, here);
    const stop = model.start();
    await settle();
    assert.equal(model.get().profiles.state, "refused");
    assert.equal(here.kept.get("newcomer"), false);
    stop();
    const next = invited();
    const again = new Model(next, here);
    const stopAgain = again.start();
    await settle();
    assert.equal(next.count("profiles"), 0);
    assert.equal(again.get().profiles.state, "offer");
    stopAgain();
});

test("where Profiles says no: plain names, one line, nothing asked again by itself", async () => {
    const plugin = invited();
    plugin.profilesDoes = "refuse";
    const model = new Model(plugin, answeredBefore());
    const stop = model.start();
    await settle();
    const refused = model.get().profiles;
    assert.equal(refused.state, "refused");
    assert.equal(refused.state === "refused" && refused.again, false);
    assert.equal(model.get().failure, "");
    assert.equal(model.get().ties!.length, 1);
    for (let i = 0; i < 3; i++) {
        plugin.emitChanged();
        await settle();
    }
    assert.equal(plugin.count("profiles"), 1);
    // "Ask again" is one more call; allowed now, the names come.
    plugin.profilesDoes = "answer";
    model.askProfilesAgain();
    await settle();
    assert.equal(plugin.count("profiles"), 2);
    assert.equal(model.get().known.inviter.display_name, "Ina Viter");
    stop();
});

test("asked again and refused again, the line says so", async () => {
    const plugin = invited();
    plugin.profilesDoes = "refuse";
    const model = new Model(plugin, answeredBefore());
    const stop = model.start();
    await settle();
    model.askProfilesAgain();
    await settle();
    const refused = model.get().profiles;
    assert.ok(refused.state === "refused" && refused.again);
    stop();
});

test("more than fifty people are asked about fifty at a time, one call after another", async () => {
    const plugin = new FakePlugin();
    plugin.ties = Array.from({ length: 120 }, (_, i) => tie(`p${String(i).padStart(3, "0")}`, PSI, { you_extend: 1 }));
    const model = new Model(plugin, answeredBefore());
    const stop = model.start();
    await settle();
    assert.equal(model.get().ties!.length, 120);
    assert.equal(plugin.count("people"), 3);
    assert.deepEqual(plugin.calls.filter((c) => c.method === "profiles").map((c) => (c.args as { accounts: string[] }).accounts.length), [50, 50, 20]);
    stop();
});

test("after a command the figures are the chain's, read again; and `changed` reads again", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const before = plugin.count("people");
    // 250 PSI.
    const done = await model.extend("inviter", PSI, 2500000n, 0, true);
    // (The sentence is the plugin's, shown as it is: the played one says what it was sent.)
    assert.equal(done.text, "You extend @inviter good will of 2500000 steps of unit 1002.");
    // Read again before the command's promise settled: what the screen shows now is the chain's.
    assert.ok(plugin.count("people") > before);
    assert.equal(model.get().ties![0].you_extend, 2500000n);
    const then = plugin.count("people");
    plugin.ties[0] = { ...plugin.ties[0], they_extend: 3000000 };
    plugin.emitChanged();
    await settle();
    assert.ok(plugin.count("people") > then);
    assert.equal(model.get().ties![0].they_extend, 3000000n);
    stop();
});

test("good will is extended in the unit's code, the amount as the digits of its whole steps", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    await model.extend("inviter", PSI, 2500000n, 2500, false);
    // The most an amount may be, and one beyond what a number holds exactly: each goes as its own digits.
    await model.extend("bob", JPY, 9000000000000000n, 0, true);
    await model.extend("bob", BTC, 9007199254740993n, 0, true);
    // Ending good will is extending none.
    await model.extend("bob", JPY, 0n, 0, true);
    assert.deepEqual(plugin.sent("extend"), [
        { peer: "inviter", unit: 1002, amount: "2500000", fee_ppm: 2500, forwarding: false },
        { peer: "bob", unit: 392, amount: "9000000000000000", fee_ppm: 0, forwarding: true },
        { peer: "bob", unit: 1000, amount: "9007199254740993", fee_ppm: 0, forwarding: true },
        { peer: "bob", unit: 392, amount: "0", fee_ppm: 0, forwarding: true },
    ]);
    stop();
});

test("a quote is asked for by the unit's code and the amount's digits, with the request's secret or null for none; it goes back as it came", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const quote = await model.quote("bob", USD, 1950n, null);
    const secret = "5b".repeat(32);
    await model.quote("bob", HOUR, 300n, secret);
    assert.deepEqual(plugin.sent("quote"), [
        // No secret is null, written: not left out, and not empty text.
        { payee: "bob", unit: 840, amount: "1950", request_secret: null },
        { payee: "bob", unit: 1003, amount: "300", request_secret: secret },
    ]);
    // Asking for a quote records nothing: nothing is read again for it.
    const readings = plugin.count("people");
    await model.quote("bob", USD, 1950n, null);
    assert.equal(plugin.count("people"), readings);
    // No reference is made here for a favor: the quote carries the plugin's own.
    assert.equal(plugin.count("reference"), 0);
    const done = await model.recordFavor(quote, "thanks");
    assert.deepEqual(plugin.sent("record_favor"), [{ quote: { payee: "bob", unit: 840, amount: "1950", fee: 0, total: "1950", expires_at: 1796860860, reference: "0A".repeat(16), encoded_route: "07".repeat(491) }, memo: "thanks" }]);
    assert.equal(done.reference, "0A".repeat(16));
    assert.ok(plugin.count("people") > readings);
    stop();
});

test("a favor returned is recorded under one reference of the plugin's, asked for with the first try and handed back with every try", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    // What one open form holds.
    const once: Once = {};
    plugin.returnDoes = "refuse";
    await assert.rejects(model.recordReturn("bob", HOUR, 300n, once), /no reply came/);
    // No reply is not a no: the person tries again, and it is the same thing recorded, under the same reference.
    plugin.returnDoes = "answer";
    const done = await model.recordReturn("bob", HOUR, 300n, once);
    assert.deepEqual(plugin.sent("reference"), [{}]);
    const first = "00000000000000000000000000000001";
    assert.deepEqual(plugin.sent("record_return"), [
        { peer: "bob", unit: 1003, amount: "300", reference: first },
        { peer: "bob", unit: 1003, amount: "300", reference: first },
    ]);
    assert.equal(done.reference, first);
    // Another form is another thing to record: its own reference.
    await model.recordReturn("bob", HOUR, 300n, {});
    assert.equal(plugin.count("reference"), 2);
    assert.deepEqual(plugin.sent("record_return")[2], { peer: "bob", unit: 1003, amount: "300", reference: "00000000000000000000000000000002" });
    stop();
});

test("a request is made in the unit's code, for an amount's digits or 0 for any; its name and secret come back as the page shows them", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const made = await model.createRequest(PSI, 0n, 3600, "");
    await model.createRequest(USD, 1950n, 86400, "bob");
    assert.deepEqual(plugin.sent("create_request"), [
        { unit: 1002, amount: "0", valid_seconds: 3600, from: "" },
        { unit: 840, amount: "1950", valid_seconds: 86400, from: "bob" },
    ]);
    // The plugin writes bytes as hex digits in upper case; the page shows and shares them in lower case.
    assert.deepEqual([made.hash, made.secret, made.expires_at], ["9f".repeat(32), "5b".repeat(32), 1796864400]);
    assert.deepEqual(model.get().requests.rows.map((r) => [r.unit, r.letters, r.amount, r.from, r.hash, r.secret]), [
        [1002, "PSI", 0n, "", "9f".repeat(32), "5b".repeat(32)],
        [840, "USD", 1950n, "bob", "9f".repeat(32), "5b".repeat(32)],
    ]);
    await model.revokeRequest(made.hash);
    assert.deepEqual(plugin.sent("revoke_request"), [{ hash: "9f".repeat(32) }]);
    assert.deepEqual(model.get().requests.rows, []);
    await model.setReceiving(true);
    assert.deepEqual(plugin.sent("set_receiving"), [{ request_only: true }]);
    assert.equal(model.get().settings!.request_only, true);
    stop();
});

test("people beyond the pages read at the start are brought by \"Show more people\", held as the others are", async () => {
    const plugin = new FakePlugin();
    plugin.ties = Array.from({ length: 520 }, (_, i) => tie(`p${String(i).padStart(3, "0")}`, HOUR, { you_extend: i }));
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    assert.deepEqual([model.get().ties!.length, model.get().tiesMore], [500, true]);
    await model.morePeople();
    assert.deepEqual([model.get().ties!.length, model.get().tiesMore], [520, false]);
    const last = model.get().ties![519];
    assert.deepEqual([last.peer, last.letters, last.places, last.you_extend], ["p519", "HOUR", 2, 519n]);
    stop();
});

test("requests are read a page at a time, each held as the others are", async () => {
    const plugin = new FakePlugin();
    plugin.made = Array.from({ length: 60 }, (_, i) => ({ hash: i.toString(16).toUpperCase().padStart(64, "0"), unit: USD, amount: i, expires_at: 1796864400, from: "", secret: null }));
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    assert.deepEqual([model.get().requests.rows.length, model.get().requests.more], [50, true]);
    await model.moreRequests();
    assert.deepEqual([model.get().requests.rows.length, model.get().requests.more], [60, false]);
    const last = model.get().requests.rows[59];
    assert.deepEqual([last.hash, last.amount, last.letters], ["3b".padStart(64, "0"), 59n, "USD"]);
    stop();
});

test("while the page is not shown, `changed` reads nothing, however many come; shown again, it reads as before", async () => {
    const plugin = invited();
    let shown = true;
    const model = new Model(plugin, undefined, () => shown);
    const stop = model.start();
    await settle();
    shown = false;
    const calls = plugin.calls.length;
    plugin.ties[0] = { ...plugin.ties[0], they_extend: 3000000 };
    for (let i = 0; i < 5; i++) plugin.emitChanged();
    await settle();
    await new Promise((resolve) => setTimeout(resolve, 80));
    assert.equal(plugin.calls.length, calls, "no call of the plugin in the back");
    assert.equal(model.get().ties![0].they_extend, 2000000n);
    // An event that came while shown is not read either once the page went to the back before its reading began.
    shown = true;
    plugin.emitChanged();
    shown = false;
    await new Promise((resolve) => setTimeout(resolve, 80));
    assert.equal(plugin.calls.length, calls);
    // Shown again: the page's one read on return (app.tsx, `dock.every`) is `refresh`, and news is read again as it comes.
    shown = true;
    await model.refresh(true);
    assert.equal(model.get().ties![0].they_extend, 3000000n);
    const then = plugin.count("people");
    plugin.emitChanged();
    await settle();
    await new Promise((resolve) => setTimeout(resolve, 80));
    assert.ok(plugin.count("people") > then);
    stop();
});

test("history is read a page at a time, older entries kept when the newest are read again", async () => {
    const plugin = invited();
    plugin.entries = Array.from({ length: 120 }, (_, i) => entry(120 - i, i % 2 ? SHOWN_TO_YOU : SHOWN_BY_YOU, i % 3 ? "bob" : "inviter"));
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    assert.equal(model.get().history.rows.length, 50);
    assert.equal(model.get().history.more, true);
    await model.moreHistory();
    assert.equal(model.get().history.rows.length, 100);
    // Something new is recorded: read again, it is first, and the older hundred are still there.
    plugin.entries.unshift(entry(121, RETURNED, "bob"));
    await model.refresh();
    // (An entry's number is held as a number, whatever its size: 121 is after 99, which as text it is not.)
    const ids = model.get().history.rows.map((e) => e.id);
    assert.equal(ids[0], 121n);
    assert.equal(ids.length, 101);
    assert.deepEqual(ids, Array.from({ length: 101 }, (_, i) => BigInt(121 - i)));
    await model.moreHistory();
    await model.moreHistory();
    assert.equal(model.get().history.rows.length, 121);
    assert.equal(model.get().history.more, false);
    stop();
});

test("another account: everything read is void, and is read for the new one", async () => {
    const plugin = invited();
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    plugin.ties = [];
    plugin.entries = [];
    plugin.become("other");
    assert.equal(model.get().ties, null);
    await settle();
    assert.equal(model.get().user, "other");
    assert.deepEqual(model.get().ties, []);
    // A list with no rows has no place to go on from (the plugin's page then has an empty cursor, which is none).
    assert.deepEqual([model.get().history.end, model.get().requests.end], [null, null]);
    plugin.become(null);
    assert.equal(model.get().user, "");
    stop();
});
