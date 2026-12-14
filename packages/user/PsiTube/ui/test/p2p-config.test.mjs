// The sharing library's configuration as the page makes it, and the check
// a peer's bytes pass, with the tree's own content id code.
import test from "node:test";
import assert from "node:assert/strict";
import { register } from "node:module";

register("./common-hook.mjs", import.meta.url);
const { engineConfig, outsideAddresses } = await import("../src/p2p-config.mjs");
const { cidText, rawCid } = await import("../../../CommonApi/common/packages/common-lib/src/cid.ts");

const origin = "https://psitube.net.example";
const tracker = "wss://x-swarm.net.example/v1/socket";
const block = Uint8Array.from({ length: 5000 }, (_, i) => (i * 7) % 251);
const id = cidText(await rawCid(block));
const on = () => engineConfig({ sharing: true, swarm: { tracker, pass: "a b&c", stun: [] }, manifest: id });

test("a peer's bytes are played only if they are the block the address names", async () => {
    const { validateP2PSegment } = on();
    assert.equal(typeof validateP2PSegment, "function", "the library is given the check");
    const address = `${origin}/_block/${id}`;
    assert.equal(await validateP2PSegment(address, undefined, block.buffer), true);
    const changed = block.slice();
    changed[4000] ^= 1;
    assert.equal(await validateP2PSegment(address, undefined, changed.buffer), false, "one bit changed");
    assert.equal(await validateP2PSegment(address, undefined, block.subarray(0, 4999)), false, "a byte short");
    assert.equal(await validateP2PSegment(address, { start: 0, end: 4999 }, block.buffer), false, "a segment is a whole block, never a range");
    assert.equal(await validateP2PSegment(`${address}?x=1`, undefined, block.buffer), false, "not a block's name");
    assert.equal(await validateP2PSegment(`${origin}/other/${id}`, undefined, block.buffer), false);
});

test("on: our tracker with the pass and nothing else; off: nothing at all", () => {
    const config = on();
    assert.deepEqual(config.announceTrackers, [`${tracker}?pass=a%20b%26c`]);
    assert.deepEqual(config.rtcConfig, { iceServers: [] });
    assert.equal(config.swarmId, id);
    assert.equal(config.isP2PDisabled, false);
    assert.equal(config.isP2PUploadDisabled, false);
    const off = engineConfig({ sharing: false, swarm: { tracker, pass: "p", stun: ["stun:stun.net.example:3478"] }, manifest: id });
    assert.deepEqual([off.isP2PDisabled, off.isP2PUploadDisabled, off.announceTrackers, off.rtcConfig], [true, true, [], { iceServers: [] }], "off: no tracker and no server even if one was handed in");
    for (const sharing of ["yes", 1, undefined]) assert.equal(engineConfig({ sharing, swarm: null, manifest: id }).isP2PDisabled, true, "only true turns it on");
    assert.throws(() => engineConfig({ sharing: true, swarm: null, manifest: id }), /tracker and a pass/);
    assert.throws(() => engineConfig({ sharing: true, swarm: { tracker, pass: "p", stun: ["turn:relay.net.example"] }, manifest: id }), /no relay/);
    assert.throws(() => engineConfig({ sharing: true, swarm: { tracker, pass: "p", stun: [] }, manifest: "short" }), /manifest/);
    assert.deepEqual(engineConfig({ sharing: true, swarm: { tracker, pass: "p", stun: ["stun:stun.net.example:3478"] }, manifest: id }).rtcConfig, { iceServers: [{ urls: ["stun:stun.net.example:3478"] }] });
});

test("an address the configuration names is ours whole, or it is outside", () => {
    const allowed = ["https://psitube.net.example:8861", "wss://x-swarm.net.example:8861/v1/socket"];
    assert.deepEqual(outsideAddresses({ a: ["wss://x-swarm.net.example:8861/v1/socket?pass=1"], b: { c: "https://psitube.net.example:8861/_block/x" } }, allowed), []);
    assert.deepEqual(outsideAddresses({ a: "wss://x-swarm.net.example:88610/v1/socket" }, allowed), ["wss://x-swarm.net.example:88610"], "a longer port is another address");
    assert.deepEqual(outsideAddresses({ a: "wss://x-swarm.net.example.evil.example/v1/socket" }, allowed), ["wss://x-swarm.net.example.evil.example"]);
    assert.deepEqual(outsideAddresses({ deep: [{ ice: [{ urls: "stun:stun.l.example:19302" }] }], t: ["wss://tracker.public.example"] }, allowed).sort(), ["stun:stun.l.example:19302", "wss://tracker.public.example"]);
});
