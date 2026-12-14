// Whether visitors must sign in, as the admin page asks and sets it
// (src/lib/visitor-gate.ts): against a stand-in for x-http's route made
// here (NOT the node's code).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { parseGate, visitorGate } from "../src/lib/visitor-gate.ts";

const ADDRESS = "https://x-http.example.test/identity_gate";

/** x-http's route: it keeps one flag. `takes`: whether a PUT changes it. */
const node = ({ required = false, takes = true, get } = {}) => {
    const state = { required, sent: [] };
    const ask = async (address, init = {}) => {
        state.sent.push({ address, method: init.method ?? "GET", headers: init.headers ?? {}, body: init.body });
        if (init.method === "PUT") {
            if (takes) state.required = JSON.parse(init.body).required;
            return new Response(null, { status: 200 });
        }
        return get ? get() : new Response(JSON.stringify({ required: state.required }), { status: 200, headers: { "Content-Type": "application/json" } });
    };
    return { state, ask };
};

test("only the node's own yes or no is taken for an answer", () => {
    assert.equal(parseGate({ required: true }), true);
    assert.equal(parseGate({ required: false }), false);
    // (The fault: anything that is not "true" shown as "visitors need not sign in".)
    for (const not of [undefined, null, {}, [], "true", { required: "true" }, { required: 1 }, { required: null }]) assert.equal(parseGate(not), undefined, JSON.stringify(not));
});

test("reading: the node's answer, and an error where there is none", async () => {
    for (const required of [true, false]) assert.equal(await visitorGate(node({ required }).ask, ADDRESS).required(), required);
    // (The faults: a refusal, or a page of another service's, read as "off".)
    await assert.rejects(visitorGate(node({ get: () => new Response("Not authorized", { status: 401 }) }).ask, ADDRESS).required(), /refused .* \(401\): Not authorized/);
    await assert.rejects(visitorGate(node({ get: () => new Response("<html>", { status: 200 }) }).ask, ADDRESS).required(), /is not one/);
    await assert.rejects(visitorGate(node({ get: () => new Response("{}", { status: 200 }) }).ask, ADDRESS).required(), /is not one/);
});

test("setting: one PUT of what was asked for, and the answer is what the node then says", async () => {
    for (const on of [true, false]) {
        const n = node({ required: !on });
        assert.equal(await visitorGate(n.ask, ADDRESS).set(on), on);
        const put = n.state.sent.filter((s) => s.method === "PUT");
        assert.equal(put.length, 1);
        assert.equal(put[0].address, ADDRESS);
        assert.equal(put[0].headers["Content-Type"], "application/json");
        // (The fault: the opposite sent, or another member the node does not read.)
        assert.deepEqual(JSON.parse(put[0].body), { required: on });
        assert.equal(n.state.required, on);
    }
});

test("a change the node did not make is an error, not a switch that moved", async () => {
    // (The fault: the page showing what it asked for while the node goes on as before.)
    await assert.rejects(visitorGate(node({ required: false, takes: false }).ask, ADDRESS).set(true), /still says that visitors need not sign in/);
    await assert.rejects(visitorGate(node({ required: true, takes: false }).ask, ADDRESS).set(false), /still says that visitors must sign in/);
    const refusing = async (address, init = {}) => (init.method === "PUT" ? new Response("Not authorized", { status: 401 }) : new Response('{"required":false}', { status: 200 }));
    await assert.rejects(visitorGate(refusing, ADDRESS).set(true), /refused the change \(401\): Not authorized/);
});
