// The rtc module that has no carrier (./none.ts): what it tells the plugin
// and what the call buttons become.
import { describe, expect, it } from "vitest";

import { FakePlugin, hex16 } from "@/test/fake-plugin";

import { noRtc } from "./none";

describe("the rtc module with no carrier", () => {
    it("says the introducer is not reachable, and answers a request for a connection with `rtc_failed`", async () => {
        const plugin = new FakePlugin("alice");
        const rtc = noRtc();
        const stop = rtc.start(plugin, "alice");
        expect(plugin.made("intro_state")).toEqual([{ up: false }]);
        plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
        plugin.emit("rtc_answer", { cid: "c2", account: "bob", device: "00".repeat(16), sdp: "v=0" });
        expect(plugin.made("rtc_failed")).toEqual([{ cid: "c1" }, { cid: "c2" }]);
        stop();
        plugin.emit("rtc_offer", { cid: "c3", account: "bob", device: "00".repeat(16) });
        expect(plugin.made("rtc_failed")).toHaveLength(2);
    });

    it("passes the call buttons to the plugin and keeps what was pressed of the media, with no route to say", async () => {
        const plugin = new FakePlugin("alice").dm(1, "bob");
        const rtc = noRtc();
        await expect(rtc.startCall(hex16(1), true)).rejects.toThrow("Chat is still starting.");
        rtc.start(plugin, "alice");
        const call = await rtc.startCall(hex16(1), true);
        expect(plugin.made("call_start")).toEqual([{ conv: hex16(1), video: true }]);
        await rtc.accept(call);
        await rtc.decline(call);
        await rtc.hangup(call);
        expect(plugin.calls.slice(-3).map((c) => [c.method, c.args])).toEqual([["call_accept", { call }], ["call_decline", { call }], ["call_hangup", { call }]]);
        let told = 0;
        rtc.subscribe(() => told++);
        const nothing = { screen: false, speaking: false, offline: false, people: {} };
        expect(rtc.media(call)).toEqual({ muted: false, camera: false, route: null, ...nothing });
        rtc.setMuted(call, true);
        rtc.setCamera(call, true);
        expect(rtc.media(call)).toEqual({ muted: true, camera: true, route: null, ...nothing });
        expect(told).toBe(2);
        rtc.setScreen(call, true);
        expect(rtc.media(call).screen).toBe(true);
        expect(told).toBe(3);
        // (No media is built: nothing is known against any device, so no control is held back for one.)
        expect(rtc.access()).toEqual({ microphone: "ok", camera: "ok", screen: "ok" });
    });
});
