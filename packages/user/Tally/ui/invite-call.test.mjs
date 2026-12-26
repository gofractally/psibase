import assert from "node:assert/strict";
import { test } from "node:test";

import { inviteCall } from "./src/lib/invite-call.ts";

const first = { token: "claim-one", data: { id: 42, payload: "encrypted-one" } };
const second = { token: "claim-two", data: { id: 43, payload: "encrypted-two" } };

for (const method of ["createInvite", "addGroupInvite", "renewGroupInvite"]) {
    test(`${method} prepares once and submits only public invite data`, async () => {
        const calls = [];
        const call = async (name, args) => {
            calls.push([name, args]);
            if (name === "prepareInvites") return [first];
        };
        const link = await inviteCall(call, method, [1, 2, 3]);
        assert.deepEqual(calls, [
            ["prepareInvites", [1]],
            [method, [1, 2, 3, first.data]],
        ]);
        assert.deepEqual(link, { inviteId: 42, inviteToken: "claim-one" });
    });
}

test("group funding and creation use a single submission in label order", async () => {
    const params = ["Trip", ["alice"], ["Bob", "Carol"]];
    const calls = [];
    const links = await inviteCall(async (name, args) => {
        calls.push([name, args]);
        if (name === "prepareInvites") return [first, second];
    }, "createInvitedGroup", params);
    assert.deepEqual(calls, [
        ["prepareInvites", [2]],
        ["createInvitedGroup", [...params, [first.data, second.data]]],
    ]);
    assert.deepEqual(links.map((link) => link.inviteId), [42, 43]);
});

test("an incomplete batch is not submitted", async () => {
    const calls = [];
    await assert.rejects(inviteCall(async (name) => {
        calls.push(name);
        return [first];
    }, "createInvitedGroup", ["Trip", [], ["Bob", "Carol"]]));
    assert.deepEqual(calls, ["prepareInvites"]);
});

test("a failed submission does not return a claim link", async () => {
    await assert.rejects(inviteCall(async (name) => {
        if (name === "prepareInvites") return [first];
        throw new Error("cancelled");
    }, "createInvite", []), /cancelled/);
});
