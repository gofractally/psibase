// dock.hosts (src/dock.ts): what a page asks the dock about a host outside
// the network, and how the dock's answers are matched to the questions.
import assert from "node:assert/strict";
import { test } from "node:test";

const { HostRefused, hostsHeard, hostsOf } = await import("../src/dock.ts");

const make = (inDock = true) => {
    const state = { next: 1, waiting: new Map() };
    const sent = [];
    const hosts = hostsOf({ hello: async () => (inDock ? {} : null), inDock: () => inDock, post: (m) => sent.push(m), state: () => state });
    return { state, sent, hosts, heard: (said) => hostsHeard(state, said) };
};
const turn = () => new Promise((r) => setTimeout(r, 0));

test("a page that is not in the dock is told so, and nothing is posted", async () => {
    const { hosts, sent } = make(false);
    await assert.rejects(hosts.allow("nordhost.example", { ask: true }), (e) => e instanceof HostRefused && e.reason === "no-dock");
    assert.equal(sent.length, 0);
});

test("the person's answer comes back for the question that was asked", async () => {
    const { hosts, sent, heard } = make();
    const first = hosts.allow("nordhost.example", { ask: true });
    const second = hosts.allow("kumo.example");
    await turn();
    assert.deepEqual(sent, [
        { type: "host", id: 1, op: "allow", domain: "nordhost.example", ask: true },
        { type: "host", id: 2, op: "allow", domain: "kumo.example", ask: false },
    ]);
    heard({ type: "host-allowed", id: 2, allowed: false });
    heard({ type: "host-allowed", id: 1, allowed: true });
    assert.equal(await first, true);
    assert.equal(await second, false);
    // Anything but `true` is a no; an answer with no question is nothing.
    const third = hosts.allow("x.example", { ask: true });
    await turn();
    heard({ type: "host-allowed", id: 99, allowed: true });
    heard({ type: "host-allowed", id: 3, allowed: "yes" });
    assert.equal(await third, false);
});

test("a refusal says why, and one that names no known reason is a refusal all the same", async () => {
    const { hosts, heard, state } = make();
    const a = hosts.allow("nordhost.example", { ask: true });
    const b = hosts.allow("nordhost.example", { ask: true });
    await turn();
    heard({ type: "host-refused", id: 1, reason: "not-approved", why: "Files may not contact nordhost.example" });
    heard({ type: "host-refused", id: 2, reason: "something else" });
    await assert.rejects(a, (e) => e instanceof HostRefused && e.reason === "not-approved" && /nordhost/.test(e.message));
    await assert.rejects(b, (e) => e.reason === "refused");
    assert.equal(state.waiting.size, 0);
});

test("the dock is asked for a person's approval and nothing else: there is no request to a host", () => {
    const { hosts } = make();
    assert.deepEqual(Object.keys(hosts), ["allow", "allowList"]);
});

// A LIST OF HOSTS, ASKED ONCE (`allowList`): the same carriage as `allow` (a `host` message with a number, answered by
// `host-allowed` or `host-refused` with that number), another `op`.
test("a list is posted whole, in the order it was given, and whether the person may be asked", async () => {
    const { hosts, sent, heard } = make();
    const given = ["b.example:8443", "a.example", "c.example"];
    const asked = hosts.allowList(given, { ask: true });
    const quiet = hosts.allowList(["a.example"]);
    await turn();
    assert.deepEqual(sent, [
        { type: "host", id: 1, op: "allow-list", domains: ["b.example:8443", "a.example", "c.example"], ask: true },
        { type: "host", id: 2, op: "allow-list", domains: ["a.example"], ask: false },
    ]);
    heard({ type: "host-allowed", id: 2, allowed: [true] });
    heard({ type: "host-allowed", id: 1, allowed: [false, true, false] });
    // ONE ANSWER FOR EACH HOST, IN THE ORDER ASKED, whatever order the answers came in.
    assert.deepEqual(
        [await asked, await quiet],
        [
            [
                { domain: "b.example:8443", allowed: false },
                { domain: "a.example", allowed: true },
                { domain: "c.example", allowed: false },
            ],
            [{ domain: "a.example", allowed: true }],
        ],
    );
});

test("in a list only the dock's own true, at the host's own place, is a yes", async () => {
    const { hosts, heard } = make();
    const words = hosts.allowList(["a.example", "b.example", "c.example"], { ask: true });
    await turn();
    heard({ type: "host-allowed", id: 1, allowed: ["yes", 1, true] });
    assert.deepEqual((await words).map((one) => one.allowed), [false, false, true]);
});

test("an answer that is not as long as the list, or is no list, allows nothing", async () => {
    const { hosts, heard } = make();
    const [short, long, single] = [hosts.allowList(["a.example", "b.example"]), hosts.allowList(["a.example", "b.example"]), hosts.allowList(["a.example", "b.example"])];
    await turn();
    heard({ type: "host-allowed", id: 1, allowed: [true] });
    heard({ type: "host-allowed", id: 2, allowed: [true, true, true] });
    heard({ type: "host-allowed", id: 3, allowed: true });
    for (const answered of [short, long, single]) assert.deepEqual((await answered).map((one) => one.allowed), [false, false]);
});

test("a list the dock does not take is a refusal, as a host that is none is for `allow`; and so is a page that is not in the dock", async () => {
    const { hosts, heard, state } = make();
    const many = hosts.allowList(["a.example", "a.example"], { ask: true });
    await turn();
    heard({ type: "host-refused", id: 1, reason: "refused", why: "not a list of one to eight hosts" });
    await assert.rejects(many, (e) => e instanceof HostRefused && e.reason === "refused" && /one to eight/.test(e.message));
    assert.equal(state.waiting.size, 0);
    const outside = make(false);
    await assert.rejects(outside.hosts.allowList(["a.example"], { ask: true }), (e) => e instanceof HostRefused && e.reason === "no-dock");
});

test("the list that was given is the list that is answered, though the app changes its own afterwards", async () => {
    const { hosts, heard } = make();
    const given = ["a.example", "b.example"];
    const asked = hosts.allowList(given);
    given.reverse();
    await turn();
    heard({ type: "host-allowed", id: 1, allowed: [true, false] });
    assert.deepEqual(await asked, [
        { domain: "a.example", allowed: true },
        { domain: "b.example", allowed: false },
    ]);
});

test("the answer to a question about one host is not taken for a list's, nor a list's for one host's", async () => {
    const { hosts, heard } = make();
    const one = hosts.allow("a.example");
    const list = hosts.allowList(["a.example"]);
    await turn();
    heard({ type: "host-allowed", id: 1, allowed: [true] });
    heard({ type: "host-allowed", id: 2, allowed: true });
    assert.equal(await one, false);
    assert.deepEqual(await list, [{ domain: "a.example", allowed: false }]);
});
