// The rtc module that has no carrier (./none.ts): what it tells the plugin
// and what the call buttons become.
import { describe, expect, it } from "vitest";

import { FakePlugin, hex16 } from "@/test/fake-plugin";

import { NO_MEDIA } from "./media";
import { noRtc } from "./none";
import { MediaRefused } from "./types";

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

    it("makes no call: the buttons say, typed, that this browser cannot, and the plugin is not told; a call that rings can be declined", async () => {
        const plugin = new FakePlugin("alice").dm(1, "bob");
        const rtc = noRtc();
        rtc.start(plugin, "alice");
        const refused = await rtc.startCall(hex16(1), true).catch((e) => e);
        expect(refused).toBeInstanceOf(MediaRefused);
        expect([refused.kind, refused.video]).toEqual(["unsupported", true]);
        expect((await rtc.accept(hex16(7), false).catch((e) => e)).kind).toBe("unsupported");
        expect(plugin.made("call_start")).toEqual([]);
        expect(plugin.made("call_accept")).toEqual([]);
        await rtc.decline(hex16(7));
        await rtc.hangup(hex16(7));
        expect(plugin.calls.slice(-2).map((c) => [c.method, c.args])).toEqual([["call_decline", { call: hex16(7) }], ["call_hangup", { call: hex16(7) }]]);
        expect(rtc.media(hex16(7))).toEqual(NO_MEDIA);
        expect(rtc.route("bob")).toBeNull();
    });
});
