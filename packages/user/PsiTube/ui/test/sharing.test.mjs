// The setting and what follows from it, with common-lib's own `openSettings`
// (no stand-in for it) over a seal and a file that are memory.
import test from "node:test";
import assert from "node:assert/strict";
import { openSettings } from "../../../CommonApi/common/packages/common-lib/src/settings.ts";
import { browserCanShare, clean, mayShare, openPsiTubeSettings, paysLine, sharingState, sourceLine } from "../src/sharing.mjs";
import { OPT_IN, fromViewers, whoPays } from "../src/words.mjs";

/** A person's files and vault, as memory: what was written, and each device's own cache. */
const world = () => {
    let file = null;
    const writes = [];
    const seal = { seal: async (plain) => Uint8Array.from(plain, (b) => b ^ 0x5a), open: async (sealed) => Uint8Array.from(sealed, (b) => b ^ 0x5a) };
    const store = { read: async () => file, write: async (bytes) => void (writes.push(bytes), (file = bytes)) };
    const device = () => {
        let kept = null;
        return openPsiTubeSettings({ openSettings, account: "alice", seal, store, cache: { read: () => kept, write: (text) => (kept = text) } });
    };
    return { device, writes, put: (bytes) => (file = bytes), seal };
};
const state = (values, more = {}) => sharingState({ account: "alice", canShare: true, values, ...more });

test("sharing is off until the person turns it on, and on only by a real true", async () => {
    const settings = world().device();
    assert.equal(settings.get().peer_sharing, false, "nothing chosen: off");
    await settings.load();
    assert.equal(state(settings.get()), "off", "no file: off");
    for (const junk of [1, "true", "on", {}, [true], null]) assert.deepEqual(clean({ peer_sharing: junk }), {}, `${JSON.stringify(junk)} does not turn it on`);
    assert.deepEqual(clean({ peer_sharing: true }), { peer_sharing: true });
    assert.equal(state({ peer_sharing: "true" }), "off");
    assert.equal(state(undefined), "off");
});

test("a file that says anything but true leaves sharing off on a device that reads it", async () => {
    const w = world();
    const document = (values) => w.seal.seal(new TextEncoder().encode(JSON.stringify({ v: 1, at: 5, values })));
    w.put(await document({ peer_sharing: "yes", other: 1 }));
    const settings = w.device();
    await settings.load();
    assert.equal(state(settings.get()), "off");
    w.put(await document({ peer_sharing: true }));
    const second = w.device();
    assert.equal(state(second.get()), "off", "before the file is read, a new device has it off");
    await second.load();
    assert.equal(state(second.get()), "on");
});

test("the choice is written once, sealed, and another device of the account reads it", async () => {
    const w = world();
    const here = w.device();
    await here.load();
    here.set({ peer_sharing: true });
    assert.equal(state(here.get()), "on", "at once on this device");
    await here.flush();
    assert.equal(w.writes.length, 1);
    assert.ok(!new TextDecoder().decode(w.writes[0]).includes("peer_sharing"), "what is written is what the vault made of it, not the document");
    const there = w.device();
    assert.equal(await there.load(), true);
    assert.equal(state(there.get()), "on");
    there.set({ peer_sharing: false });
    await there.flush();
    const again = w.device();
    await again.load();
    assert.equal(state(again.get()), "off", "and turned off again");
});

test("where sharing cannot be had, a setting that says on does nothing", () => {
    const on = { peer_sharing: true };
    assert.equal(state(on), "on");
    assert.equal(state(on, { canShare: false }), "unavailable");
    assert.equal(state(on, { account: "" }), "guest");
    assert.equal(state(on, { canShare: false, account: "" }), "unavailable");
    assert.deepEqual(["on", "off", "guest", "unavailable"].map(mayShare), [true, false, false, false], "the player shares in one state only");
    assert.equal(browserCanShare({ RTCPeerConnection: class {} }), true);
    assert.equal(browserCanShare({}), false);
    assert.equal(browserCanShare({ RTCPeerConnection: undefined }), false);
});

test("the line under the player says where the segments came from", () => {
    assert.equal(sourceLine("on", { played: 30, peers: 14 }), "14 of 30 segments came from other viewers");
    assert.equal(sourceLine("on", { played: 30, peers: 0 }), "0 of 30 segments came from other viewers");
    assert.equal(sourceLine("on", { played: 1, peers: 1 }), "1 of 1 segment came from other viewers");
    assert.equal(sourceLine("on", { played: 3, peers: 9 }), "3 of 3 segments came from other viewers", "never more than were played");
    assert.equal(sourceLine("off", { played: 30, peers: 0 }), "All 30 segments came from the host");
    assert.equal(sourceLine("unavailable", { played: 1, peers: 0 }), "The 1 segment came from the host");
    assert.equal(sourceLine("on", { played: 0, peers: 0 }), null, "nothing yet: nothing said");
    assert.equal(sourceLine("off", null), null);
    assert.equal(fromViewers(14, 30), "14 of 30 segments came from other viewers");
});

test("with sharing on, paying is said for what the host sent and no more", () => {
    const video = (read, owner = "bob") => ({ read, owner });
    assert.equal(paysLine("on", { played: 30, peers: 14 }, video(2), "alice"), "You pay the host for the 16 it sent.");
    assert.equal(paysLine("on", { played: 30, peers: 14 }, video(1), "alice"), "You pay the host for the 16 it sent.", "signed in: the reader pays, on a public video too");
    assert.equal(paysLine("on", { played: 30, peers: 14 }, video(1), ""), "The channel pays the host for the 16 it sent.", "nobody signed in");
    assert.equal(paysLine("on", { played: 30, peers: 14 }, video(2), ""), "You pay the host for the 16 it sent.", "the channel pays for a public video only");
    assert.equal(paysLine("on", { played: 30, peers: 14 }, video(1, "alice"), "alice"), "You pay the host for the 16 it sent.", "the channel is the person");
    assert.equal(paysLine("on", { played: 3, peers: 3 }, video(2), "alice"), "The host sent none of them, so you pay it nothing for them.");
    assert.equal(paysLine("on", { played: 3, peers: 9 }, video(1), "alice"), "The host sent none of them, so you pay it nothing for them.");
    assert.equal(paysLine("on", { played: 3, peers: 9 }, video(1), ""), "The host sent none of them, so the channel pays it nothing for them.");
    assert.equal(paysLine("on", { played: 2, peers: 1 }, video(3), "alice"), "You pay the host for the 1 it sent.");
    // Off, or nothing taken yet: the general sentence, with no count.
    assert.equal(paysLine("off", { played: 30, peers: 0 }, video(2), "alice"), "You pay the host for what you watch from it.");
    assert.equal(paysLine("on", { played: 0, peers: 0 }, video(2), "alice"), "You pay the host for what you watch from it.");
    assert.equal(paysLine("unavailable", { played: 30, peers: 14 }, video(2), "alice"), "You pay the host for what you watch from it.", "no count of peers where there are none");
});

test("the opt-in says plainly what peers see, and who pays is said for each side", () => {
    const seen = OPT_IN.seen.join(" ");
    assert.match(seen, /see your network address \(your IP address\)/);
    assert.match(seen, /can tell that you are watching that video/);
    assert.match(seen, /tracker.*sees your account and which video you are watching/);
    const v = (read, owner = "alice") => ({ read, owner });
    assert.equal(whoPays(v(2), "bob"), "You pay the host for what you watch from it.");
    assert.equal(whoPays(v(1), "bob"), "Anyone can watch this. You pay the host for what you watch from it.", "signed in: the reader pays, on a public video too");
    assert.equal(whoPays(v(1), "alice"), "Anyone can watch this. You pay the host for views by people who are not signed in.");
    assert.equal(whoPays(v(1), ""), "Anyone can watch this. The channel pays the host for what you watch.", "nobody signed in: the channel");
    assert.equal(whoPays(v(1, ""), ""), "Anyone can watch this. The channel pays the host for what you watch.", "a guest owns nothing");
    assert.equal(whoPays(v(3), "bob"), "Only listed accounts can watch.");
});
