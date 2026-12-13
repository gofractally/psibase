import test from "node:test";
import assert from "node:assert/strict";
import { HlsJsP2PEngine } from "p2p-media-loader-hlsjs";
import { engineConfig, outsideAddresses } from "../lib/p2p-config.mjs";
import { validateP2PSegment } from "../lib/verify.mjs";

const manifest = "b".padEnd(59, "a");
const TRACKER = "wss://swarm.network.example";
const swarm = { tracker: TRACKER, pass: "body.signature", stun: [] };
/** What the library itself says it will use, its defaults merged in. */
const merged = (core) => new HlsJsP2PEngine(core === undefined ? undefined : { core }).getConfig();

test("THE LIBRARY'S OWN DEFAULTS REACH OUTSIDE, and the detector sees every one", () => {
    assert.deepEqual(outsideAddresses(merged(undefined), []).sort(), [
        "stun:global.stun.twilio.com:3478",
        "stun:stun.l.google.com:19302",
        "wss://tracker.novage.com.ua",
        "wss://tracker.openwebtorrent.com",
        "wss://tracker.webtorrent.dev",
    ]);
    // Leaving one key out is enough to reach them: this is what the one function prevents.
    assert.notDeepEqual(outsideAddresses(merged({ announceTrackers: [TRACKER] }), [TRACKER]), []);
    assert.notDeepEqual(outsideAddresses(merged({ rtcConfig: { iceServers: [] } }), [TRACKER]), []);
});

test("sharing ON: the merged configuration names our tracker and no other address, for both streams", () => {
    const config = merged(engineConfig({ sharing: true, swarm, manifest }));
    assert.deepEqual(outsideAddresses(config, [TRACKER]), []);
    for (const stream of [config.core.mainStream, config.core.secondaryStream]) {
        assert.deepEqual(stream.announceTrackers, [`${TRACKER}?pass=body.signature`]);
        assert.deepEqual(stream.rtcConfig, { iceServers: [] });
        assert.equal(stream.isP2PDisabled, false);
        assert.equal(stream.swarmId, manifest);
        assert.equal(stream.validateP2PSegment, validateP2PSegment, "a peer's bytes are checked");
    }
});

test("sharing OFF: all peer functions off, no tracker and no ICE server at all", () => {
    for (const off of [false, undefined, "1", 1]) {
        const config = merged(engineConfig({ sharing: off, swarm: off === false ? null : swarm, manifest }));
        assert.deepEqual(outsideAddresses(config, []), []);
        for (const stream of [config.core.mainStream, config.core.secondaryStream]) {
            assert.equal(stream.isP2PDisabled, true);
            assert.equal(stream.isP2PUploadDisabled, true);
            assert.deepEqual(stream.announceTrackers, []);
            assert.deepEqual(stream.rtcConfig, { iceServers: [] });
        }
    }
});

test("the network's own STUN is taken; a relay (turn:) is refused; sharing needs a pass", () => {
    const withStun = merged(engineConfig({ sharing: true, swarm: { ...swarm, stun: ["stun:relay.host.example:3478"] }, manifest }));
    assert.deepEqual(withStun.core.mainStream.rtcConfig, { iceServers: [{ urls: ["stun:relay.host.example:3478"] }] });
    assert.deepEqual(outsideAddresses(withStun, [TRACKER, "stun:relay.host.example"]), []);
    assert.throws(() => engineConfig({ sharing: true, swarm: { ...swarm, stun: ["turn:relay.host.example:3478"] }, manifest }), /no relay/);
    assert.throws(() => engineConfig({ sharing: true, swarm: { ...swarm, stun: ["stun:a.example?transport=udp,turn:b.example"] }, manifest }), /no relay/);
    assert.throws(() => engineConfig({ sharing: true, swarm: null, manifest }), /tracker and a pass/);
    assert.throws(() => engineConfig({ sharing: true, swarm: { tracker: TRACKER }, manifest }), /tracker and a pass/);
    assert.throws(() => engineConfig({ sharing: false, swarm: null, manifest: "video-7" }), /content id/);
});
