import test from "node:test";
import assert from "node:assert/strict";
import { PASS_LIFE_MS, hostKeys, openPass, signPass } from "../lib/pass.mjs";

const NOW = 1800000000000;
const body = { id: "1", manifest: "b".padEnd(59, "a"), account: "alice", charged: "alice", expires_ms: NOW + 20000 };

test("a pass the host signed opens to what it says, until it ends", async () => {
    const host = await hostKeys();
    const pass = await signPass(host.privateKey, body);
    assert.deepEqual(await openPass(host.publicKey, pass, NOW), body);
    assert.equal(await openPass(host.publicKey, pass, NOW + 20000), null, "at its end");
    assert.equal(await openPass(host.publicKey, pass, NOW - PASS_LIFE_MS), null, "a life longer than a pass may have");
});

test("another key's pass, a changed pass and a pass naming nobody are refused", async () => {
    const host = await hostKeys();
    const other = await hostKeys();
    const pass = await signPass(host.privateKey, body);
    assert.equal(await openPass(other.publicKey, pass, NOW), null);
    const [text, signature] = pass.split(".");
    const forged = btoa(atob(text.replace(/-/g, "+").replace(/_/g, "/")).replace("alice", "mallo")).replace(/=+$/, "");
    assert.equal(await openPass(host.publicKey, `${forged}.${signature}`, NOW), null);
    assert.equal(await openPass(host.publicKey, await signPass(host.privateKey, { ...body, account: "" }), NOW), null, "no anonymous socket");
    for (const junk of [null, "", "a.b.c", "x".repeat(2000), `${text}.`]) assert.equal(await openPass(host.publicKey, junk, NOW), null);
});
