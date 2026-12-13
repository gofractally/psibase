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
    await assert.rejects(hosts.fetch("nordhost.example", { method: "GET", path: "/ping" }), (e) => e.reason === "no-dock");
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

test("a request is handed over as bytes and its answer handed back as bytes", async () => {
    const { hosts, sent, heard, state } = make();
    const whole = new Uint8Array([9, 1, 2, 3, 9]);
    const asked = hosts.fetch("nordhost.example", { method: "POST", path: "/block/x", token: "ab".repeat(32), body: whole.subarray(1, 4) });
    await turn();
    assert.equal(sent[0].op, "fetch");
    assert.equal(sent[0].json, false);
    // Exactly the bytes asked for: not the buffer they were a view of.
    assert.deepEqual([...new Uint8Array(sent[0].body)], [1, 2, 3]);
    heard({ type: "host-answer", id: 1, status: 503, state: "catching-up", body: new Uint8Array([7]).buffer });
    const got = await asked;
    assert.equal(got.status, 503);
    assert.equal(got.state, "catching-up");
    assert.deepEqual([...got.body], [7]);
    assert.equal(state.waiting.size, 0);
});

test("a refusal says why, and an answer that is not one is a refusal", async () => {
    const { hosts, heard } = make();
    const a = hosts.fetch("nordhost.example", { method: "GET", path: "/ping" });
    const b = hosts.fetch("nordhost.example", { method: "GET", path: "/ping" });
    const c = hosts.fetch("nordhost.example", { method: "GET", path: "/ping" });
    await turn();
    heard({ type: "host-refused", id: 1, reason: "not-approved", why: "Files may not contact nordhost.example" });
    heard({ type: "host-answer", id: 2, status: 200, body: "not bytes" });
    heard({ type: "host-refused", id: 3, reason: "something else" });
    await assert.rejects(a, (e) => e instanceof HostRefused && e.reason === "not-approved" && /nordhost/.test(e.message));
    await assert.rejects(b, (e) => e.reason === "refused");
    await assert.rejects(c, (e) => e.reason === "refused");
});

test("a part of a file: the range goes with the request, and the whole's size comes back with the bytes", async () => {
    const { hosts, sent, heard } = make();
    const asked = hosts.fetch("nordhost.example", { method: "GET", path: "/v1/read/alice/ipfs/bafkreiabc", range: "bytes=10-19" });
    const plain = hosts.fetch("nordhost.example", { method: "GET", path: "/ping" });
    await turn();
    assert.equal(sent[0].range, "bytes=10-19");
    assert.equal("range" in sent[1], false);
    heard({ type: "host-answer", id: 1, status: 206, state: "", body: new Uint8Array(10).buffer, size: 3146505 });
    // A size that is not a count is not passed on.
    heard({ type: "host-answer", id: 2, status: 200, state: "", body: new Uint8Array(1).buffer, size: "many" });
    assert.deepEqual([(await asked).status, (await asked).size, (await asked).body.length], [206, 3146505, 10]);
    assert.equal("size" in (await plain), false);
});
