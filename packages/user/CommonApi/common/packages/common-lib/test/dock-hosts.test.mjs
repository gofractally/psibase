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
    assert.deepEqual(Object.keys(hosts), ["allow"]);
});
