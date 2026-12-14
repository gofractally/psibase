// The model against a fake plugin: what is read, when it is read again,
// and that names and pictures never hold the people back.
import assert from "node:assert/strict";
import { test } from "node:test";

import { Model } from "./model";
import { FakePlugin, entry, settle, tie } from "./test/fake-plugin";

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
    plugin.ties = [tie("inviter", "PSI", { shown_to_you: "200", they_extend: "200", can_flow_to_them: "200" })];
    plugin.entries = [entry(1, "INVITE_SHOWN_TO_YOU", "inviter")];
    plugin.people = { inviter: { account: "inviter", display_name: "Ina Viter", avatar: "/avatar/inviter" } };
    return plugin;
};

test("it opens on every tie in every denomination, with one reading each", async () => {
    const plugin = invited();
    plugin.ties.push(tie("inviter", "HOURS", { you_extend: "3" }), tie("bob", "USD"));
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    const s = model.get();
    assert.equal(s.user, "newcomer");
    assert.deepEqual(s.ties!.map((t) => `${t.peer}/${t.symbol}`), ["inviter/PSI", "inviter/HOURS", "bob/USD"]);
    assert.equal(s.history.rows[0].kind, "INVITE_SHOWN_TO_YOU");
    assert.equal(s.settings!.routing_ready, true);
    // No call names a denomination to choose: people are asked for whole.
    assert.deepEqual(plugin.calls.filter((c) => c.method === "people").map((c) => Object.keys(c.args as object)), [["page"]]);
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
    plugin.ties = Array.from({ length: 120 }, (_, i) => tie(`p${String(i).padStart(3, "0")}`, "PSI", { you_extend: "1" }));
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
    const done = await model.extend("inviter", "PSI", "250", 0, true);
    assert.match(done.text, /You extend @inviter good will of 250 PSI\./);
    // Read again before the command's promise settled: what the screen shows now is the chain's.
    assert.ok(plugin.count("people") > before);
    assert.equal(model.get().ties![0].you_extend, "250");
    const then = plugin.count("people");
    plugin.ties[0] = { ...plugin.ties[0], they_extend: "300" };
    plugin.emitChanged();
    await settle();
    assert.ok(plugin.count("people") > then);
    assert.equal(model.get().ties![0].they_extend, "300");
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
    plugin.ties[0] = { ...plugin.ties[0], they_extend: "300" };
    for (let i = 0; i < 5; i++) plugin.emitChanged();
    await settle();
    await new Promise((resolve) => setTimeout(resolve, 80));
    assert.equal(plugin.calls.length, calls, "no call of the plugin in the back");
    assert.equal(model.get().ties![0].they_extend, "200");
    // An event that came while shown is not read either once the page went to the back before its reading began.
    shown = true;
    plugin.emitChanged();
    shown = false;
    await new Promise((resolve) => setTimeout(resolve, 80));
    assert.equal(plugin.calls.length, calls);
    // Shown again: the page's one read on return (app.tsx, `dock.every`) is `refresh`, and news is read again as it comes.
    shown = true;
    await model.refresh(true);
    assert.equal(model.get().ties![0].they_extend, "300");
    const then = plugin.count("people");
    plugin.emitChanged();
    await settle();
    await new Promise((resolve) => setTimeout(resolve, 80));
    assert.ok(plugin.count("people") > then);
    stop();
});

test("history is read a page at a time, older entries kept when the newest are read again", async () => {
    const plugin = invited();
    plugin.entries = Array.from({ length: 120 }, (_, i) => entry(120 - i, i % 2 ? "SHOWN_TO_YOU" : "SHOWN_BY_YOU", i % 3 ? "bob" : "inviter"));
    const model = new Model(plugin);
    const stop = model.start();
    await settle();
    assert.equal(model.get().history.rows.length, 50);
    assert.equal(model.get().history.more, true);
    await model.moreHistory();
    assert.equal(model.get().history.rows.length, 100);
    // Something new is recorded: read again, it is first, and the older hundred are still there.
    plugin.entries.unshift(entry(121, "RETURNED", "bob"));
    await model.refresh();
    const ids = model.get().history.rows.map((e) => Number(e.id));
    assert.equal(ids[0], 121);
    assert.equal(ids.length, 101);
    assert.deepEqual(ids, [...ids].sort((a, b) => b - a));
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
    plugin.become(null);
    assert.equal(model.get().user, "");
    stop();
});
