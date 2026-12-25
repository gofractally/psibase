// The rtc module that makes data channels (./live.ts), over a played
// RTCPeerConnection: what it makes of the plugin's events, what it reads
// from the descriptions, how long it waits, how much it hands the channel,
// and what it says when something ends.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakePlugin, hex16 } from "@/test/fake-plugin";
import { unanswered } from "@/test/unanswered";

import { GATHER_MS, HIGH_WATER, LABEL, MAX_FRAME, MAX_SDP, OPEN_MS, PRESENCE_MS, configOf, fingerprintOf, fitted, gathered, liveRtc, routeOf } from "./live";
import type { IceServers } from "./types";

const FP_A = Array.from({ length: 32 }, (_, i) => (i + 1).toString(16).padStart(2, "0").toUpperCase()).join(":");
const FP_B = Array.from({ length: 32 }, (_, i) => (i + 0x41).toString(16).padStart(2, "0").toUpperCase()).join(":");
const hexOf = (fp: string) => fp.replace(/:/g, "").toLowerCase();
const sdpOf = (fp: string, more = "") => `v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\ns=-\r\na=fingerprint:sha-256 ${fp}\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n${more}`;

class Target {
    private heard = new Map<string, Set<(event: unknown) => void>>();
    addEventListener(type: string, listener: (event: unknown) => void) {
        if (!this.heard.has(type)) this.heard.set(type, new Set());
        this.heard.get(type)!.add(listener);
    }
    removeEventListener(type: string, listener: (event: unknown) => void) {
        this.heard.get(type)?.delete(listener);
    }
    fire(type: string, event: object = {}) {
        for (const listener of [...(this.heard.get(type) ?? [])]) listener(event);
    }
    listeners(type: string) {
        return this.heard.get(type)?.size ?? 0;
    }
}

class Channel extends Target {
    readyState = "connecting";
    binaryType = "blob";
    bufferedAmount = 0;
    bufferedAmountLowThreshold = 0;
    sent: number[][] = [];
    closed = 0;
    /** What is handed over stays "buffered" until a test says it went. */
    holds = false;
    constructor(public label: string) {
        super();
    }
    send(bytes: Uint8Array) {
        this.sent.push([...bytes]);
        if (this.holds) this.bufferedAmount += bytes.length;
    }
    close() {
        this.closed++;
        this.readyState = "closed";
    }
    opens() {
        this.readyState = "open";
        this.fire("open");
    }
    hears(data: unknown) {
        this.fire("message", { data });
    }
}

class Pc extends Target {
    iceGatheringState = "new";
    connectionState = "new";
    localDescription: { type: string; sdp: string } | null = null;
    remoteDescription: { type: string; sdp: string } | null = null;
    currentLocalDescription: { type: string; sdp: string } | null = null;
    currentRemoteDescription: { type: string; sdp: string } | null = null;
    channel?: Channel;
    closed = 0;
    did: string[] = [];
    stats: Record<string, unknown>[] = [];
    constructor(
        public config: RTCConfiguration,
        private fp = FP_A,
    ) {
        super();
    }
    createDataChannel(label: string, options: { ordered?: boolean }) {
        this.did.push(`channel ${label} ${options.ordered}`);
        return (this.channel = new Channel(label));
    }
    async createOffer() {
        return { type: "offer", sdp: sdpOf(this.fp) };
    }
    async createAnswer() {
        return { type: "answer", sdp: sdpOf(this.fp) };
    }
    async setLocalDescription(d: { type: string; sdp: string }) {
        this.did.push(`local ${d.type}`);
        this.localDescription = d;
        this.iceGatheringState = "gathering";
    }
    async setRemoteDescription(d: { type: string; sdp: string }) {
        if (d.sdp === "bad") throw new Error("not a description");
        this.did.push(`remote ${d.type}`);
        this.remoteDescription = this.currentRemoteDescription = d;
    }
    /** Gathering ends: the description has its candidates. */
    gathers(candidates = "a=candidate:1 1 udp 1 192.0.2.7 5000 typ host\r\n") {
        this.localDescription = { type: this.localDescription!.type, sdp: this.localDescription!.sdp + candidates };
        this.iceGatheringState = "complete";
        this.fire("icegatheringstatechange");
    }
    async getStats() {
        return { forEach: (each: (one: Record<string, unknown>) => void) => this.stats.forEach(each) };
    }
    close() {
        this.closed++;
        this.connectionState = "closed";
    }
}

const settle = async () => {
    for (let i = 0; i < 30; ++i) await Promise.resolve();
};

/** What the plugin refused and nobody heard, since the test began. */
const left = unanswered();

/** `noPc`: the browser makes no connection (the constructor throws). */
const made = (more: { inDock?: boolean; noIntroducer?: boolean; ice?: IceServers; present?: Record<string, boolean | "fail">; noPc?: boolean } = {}) => {
    const plugin = new FakePlugin("alice").dm(1, "bob").dm(2, "carol").group(3, "Trip", ["alice", "bob", "dave"]);
    const pcs: Pc[] = [];
    const asked: string[] = [];
    let periodic: { ms: number; work: () => unknown } | undefined;
    let leave: (() => void) | undefined;
    const rtc = liveRtc({
        peer: {
            present: () =>
                more.inDock === false
                    ? Promise.reject(Object.assign(new Error("no dock"), { code: "not-in-dock" }))
                    : more.noIntroducer
                      ? Promise.reject(Object.assign(new Error("this dock has no introducer"), { code: "unavailable" }))
                      : Promise.resolve(),
            isPresent: async (account) => {
                asked.push(account);
                const is = more.present?.[account] ?? false;
                if (is === "fail") throw new Error("the dock did not answer");
                return is;
            },
            iceServers: async () => more.ice ?? { stun: [], turn: [] },
        },
        make: (config) => {
            if (more.noPc) throw new Error("this browser makes no connection");
            const pc = new Pc(config);
            pcs.push(pc);
            return pc as unknown as RTCPeerConnection;
        },
        every: (ms, work) => {
            periodic = { ms, work };
            return () => (periodic = undefined);
        },
        onLeave: (run) => {
            leave = run;
            return () => (leave = undefined);
        },
    });
    return { plugin, rtc, pcs, asked, turn: () => periodic?.work(), period: () => periodic?.ms, leave: () => leave?.() };
};

/** A connection this side offers, brought to an open channel. */
const opened = async (t: ReturnType<typeof made>, cid = "c1") => {
    t.plugin.emit("rtc_offer", { cid, account: "bob", device: "00".repeat(16) });
    await settle();
    const pc = t.pcs.at(-1)!;
    pc.gathers();
    await settle();
    t.plugin.emit("rtc_accept", { cid, sdp: sdpOf(FP_B) });
    await settle();
    pc.channel!.opens();
    await settle();
    return pc;
};

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe("what is read from a description", () => {
    it("reads the SHA-256 fingerprint as hex of 32 bytes, whatever its case and wherever it stands", () => {
        expect(fingerprintOf(sdpOf(FP_A))).toBe(hexOf(FP_A));
        expect(fingerprintOf(`v=0\nm=application 9 x\nA=FINGERPRINT:SHA-256 ${FP_A.toLowerCase()}\n`)).toBe(hexOf(FP_A));
        // The same one said twice (for the session and for the media) is one.
        expect(fingerprintOf(sdpOf(FP_A, `a=fingerprint:sha-256 ${FP_A}\r\n`))).toBe(hexOf(FP_A));
    });

    it("says nothing where there is none, where it is another hash's or size, or where two differ", () => {
        expect(fingerprintOf(undefined)).toBeNull();
        expect(fingerprintOf("v=0\r\n")).toBeNull();
        expect(fingerprintOf(`a=fingerprint:sha-1 ${FP_A.slice(0, 59)}\r\n`)).toBeNull();
        expect(fingerprintOf(`a=fingerprint:sha-256 ${FP_A.slice(0, 59)}\r\n`)).toBeNull();
        expect(fingerprintOf(`a=fingerprint:sha-256 ${FP_A.replace("01", "ZZ")}\r\n`)).toBeNull();
        expect(fingerprintOf(sdpOf(FP_A, `a=fingerprint:sha-256 ${FP_B}\r\n`))).toBeNull();
    });

    it("gives a connection the dock's servers and no others", () => {
        expect(configOf({ stun: [], turn: [] })).toEqual({ iceServers: [] });
        expect(configOf({ stun: ["stun:node.example:3478"], turn: [{ urls: ["turn:node.example:3478"], username: "u", credential: "c", expires: 9 }] })).toEqual({
            iceServers: [{ urls: "stun:node.example:3478" }, { urls: ["turn:node.example:3478"], username: "u", credential: "c" }],
        });
    });

    it("says how the bytes travel by the candidate pair in use", async () => {
        const pc = new Pc({});
        expect(await routeOf(pc as unknown as RTCPeerConnection)).toBeNull();
        pc.stats = [
            { type: "transport", id: "t", selectedCandidatePairId: "p2" },
            { type: "candidate-pair", id: "p1", localCandidateId: "r", remoteCandidateId: "h2" },
            { type: "candidate-pair", id: "p2", localCandidateId: "h1", remoteCandidateId: "h2" },
            { type: "local-candidate", id: "h1", candidateType: "host" },
            { type: "local-candidate", id: "r", candidateType: "relay" },
            { type: "remote-candidate", id: "h2", candidateType: "srflx" },
        ];
        expect(await routeOf(pc as unknown as RTCPeerConnection)).toBe("direct");
        pc.stats[0].selectedCandidatePairId = "p1";
        expect(await routeOf(pc as unknown as RTCPeerConnection)).toBe("relayed");
    });
});

describe("a description with its candidates", () => {
    it("is waited for until gathering is complete, and no longer", async () => {
        const pc = new Pc({});
        await pc.setLocalDescription({ type: "offer", sdp: sdpOf(FP_A) });
        let done = false;
        void gathered(pc as unknown as RTCPeerConnection).then(() => (done = true));
        await vi.advanceTimersByTimeAsync(GATHER_MS / 2);
        expect(done).toBe(false);
        pc.gathers();
        await settle();
        expect(done).toBe(true);
        expect(pc.listeners("icegatheringstatechange") + pc.listeners("icecandidate")).toBe(0);
    });

    it("is taken as it is when the time is up, and at once when the last candidate (null) is told or all are there already", async () => {
        const slow = new Pc({});
        let done = 0;
        void gathered(slow as unknown as RTCPeerConnection).then(() => done++);
        await vi.advanceTimersByTimeAsync(GATHER_MS - 1);
        expect(done).toBe(0);
        await vi.advanceTimersByTimeAsync(1);
        expect(done).toBe(1);
        const last = new Pc({});
        void gathered(last as unknown as RTCPeerConnection).then(() => done++);
        last.fire("icecandidate", { candidate: { candidate: "a" } });
        await settle();
        expect(done).toBe(1);
        last.fire("icecandidate", { candidate: null });
        await settle();
        expect(done).toBe(2);
        const ready = new Pc({});
        ready.iceGatheringState = "complete";
        await gathered(ready as unknown as RTCPeerConnection);
    });
});

describe("the rtc module that makes data channels", () => {
    it("tells the plugin at the start that the introducer is there, in the dock; that it is not, outside it or in a dock that has none", async () => {
        const inDock = made();
        inDock.rtc.start(inDock.plugin, "alice");
        await settle();
        expect(inDock.plugin.made("intro_state")).toEqual([{ up: true }]);
        for (const more of [{ inDock: false }, { noIntroducer: true }]) {
            const t = made(more);
            t.rtc.start(t.plugin, "alice");
            await settle();
            expect(t.plugin.made("intro_state")).toEqual([{ up: false }]);
            // Nobody is asked who is here where there is no introducer to ask.
            expect(t.asked).toEqual([]);
            // A connection is made all the same (the chain's signal carries its offer), with no server.
            t.plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
            await settle();
            expect(t.pcs[0].config).toEqual({ iceServers: [] });
        }
    });

    it("makes an offer: one ordered channel, the candidates waited for, then `rtc_local` with them", async () => {
        const t = made({ ice: { stun: ["stun:node.example:3478"], turn: [] } });
        t.rtc.start(t.plugin, "alice");
        await settle();
        t.plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
        await settle();
        const pc = t.pcs[0];
        expect(pc.config).toEqual({ iceServers: [{ urls: "stun:node.example:3478" }] });
        expect(pc.did).toEqual([`channel ${LABEL} true`, "local offer"]);
        expect(t.plugin.made("rtc_local")).toEqual([]);
        pc.gathers();
        await settle();
        const [said] = t.plugin.made("rtc_local") as { cid: string; sdp: string }[];
        expect(said.cid).toBe("c1");
        expect(said.sdp).toContain("a=candidate:1 1 udp 1 192.0.2.7 5000 typ host");
    });

    it("sends a large description whole, and leaves out candidates only above what the plugin takes: the last of the kind there are most of", async () => {
        const candidate = (n: number, kind: string) => `a=candidate:${n} 1 udp ${2_000_000_000 - n} 10.${n % 250}.${(n >> 3) % 250}.${(n * 7) % 250} ${40_000 + n} typ ${kind}${kind === "host" ? "" : " raddr 10.0.0.1 rport 9"}\r\n`;
        const withHosts = (hosts: number) => Array.from({ length: hosts }, (_, n) => candidate(n, "host")).join("") + candidate(900, "srflx") + candidate(901, "relay") + candidate(902, "relay") + "a=end-of-candidates\r\n";
        // 9 KB (more than the introducer passes in one blob, 4096 bytes): as it is. The plugin sends it in parts.
        const some = made();
        some.rtc.start(some.plugin, "alice");
        await settle();
        some.plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
        await settle();
        some.pcs[0].gathers(withHosts(150));
        await settle();
        const [whole] = some.plugin.made("rtc_local") as { cid: string; sdp: string }[];
        expect(whole.sdp.length).toBeGreaterThan(8_000);
        expect(whole.sdp).toBe(some.pcs[0].localDescription!.sdp);

        // 40 KB: cut to what the plugin takes. Hosts go, from the last; the others and everything else stay.
        const many = made();
        many.rtc.start(many.plugin, "alice");
        await settle();
        many.plugin.emit("rtc_offer", { cid: "c2", account: "bob", device: "00".repeat(16) });
        await settle();
        many.pcs[0].gathers(withHosts(700));
        await settle();
        const full = many.pcs[0].localDescription!.sdp;
        const [cut] = many.plugin.made("rtc_local") as { cid: string; sdp: string }[];
        expect(full.length).toBeGreaterThan(40_000);
        expect(cut.sdp.length).toBeLessThanOrEqual(MAX_SDP);
        expect(cut.sdp.length).toBeGreaterThan(MAX_SDP - 100);
        const kept = cut.sdp.split("\r\n");
        const lines = full.split("\r\n");
        // What is left is the description's lines in their order, less some candidates ...
        expect(kept.every((line) => lines.includes(line))).toBe(true);
        expect(lines.filter((line) => !kept.includes(line)).every((line) => line.startsWith("a=candidate:") && line.endsWith("typ host"))).toBe(true);
        // ... the FIRST hosts, with no gap; the reflexive one, both relays, the fingerprint, the end mark.
        const hosts = kept.filter((line) => line.endsWith("typ host"));
        expect(hosts).toEqual(lines.filter((line) => line.endsWith("typ host")).slice(0, hosts.length));
        expect(hosts.length).toBeGreaterThan(100);
        expect(kept.filter((line) => / typ (srflx|relay) /.test(line))).toHaveLength(3);
        expect(fingerprintOf(cut.sdp)).toBe(fingerprintOf(full));
        expect(kept).toContain("a=end-of-candidates");
        // A description that fits is not touched; one with nothing to leave out is handed on as it is (the plugin refuses it).
        expect(fitted(whole.sdp)).toBe(whole.sdp);
        expect(fitted("v=0\r\n" + "a=x:".padEnd(13_000, "y"))).toHaveLength(13_005);
    });

    it("sends the description as it is after two seconds where gathering does not end", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        t.plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
        await vi.advanceTimersByTimeAsync(GATHER_MS - 10);
        expect(t.plugin.made("rtc_local")).toEqual([]);
        await vi.advanceTimersByTimeAsync(10);
        expect(t.plugin.made("rtc_local")).toEqual([{ cid: "c1", sdp: sdpOf(FP_A) }]);
    });

    it("takes an offer and makes the answer; the channel is the one the other side made, and no other", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        t.plugin.emit("rtc_answer", { cid: "c2", account: "bob", device: "00".repeat(16), sdp: sdpOf(FP_B) });
        await settle();
        const pc = t.pcs[0];
        expect(pc.did).toEqual(["remote offer", "local answer"]);
        pc.gathers();
        await settle();
        expect(t.plugin.made("rtc_local")).toHaveLength(1);
        const other = new Channel("something-else");
        pc.fire("datachannel", { channel: other });
        expect(other.closed).toBe(1);
        const channel = new Channel(LABEL);
        pc.fire("datachannel", { channel });
        channel.opens();
        await settle();
        expect(channel.binaryType).toBe("arraybuffer");
        expect(t.plugin.made("rtc_open")).toEqual([{ cid: "c2", fp_local: hexOf(FP_A), fp_remote: hexOf(FP_B) }]);
        // A second channel of the same label is not taken.
        const second = new Channel(LABEL);
        pc.fire("datachannel", { channel: second });
        expect(second.closed).toBe(1);
    });

    it("tells the fingerprints of the descriptions in use when the channel opens, then the frames, in order", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        const pc = await opened(t);
        expect(t.plugin.made("rtc_open")).toEqual([{ cid: "c1", fp_local: hexOf(FP_A), fp_remote: hexOf(FP_B) }]);
        pc.channel!.hears(new Uint8Array([1, 2, 3]).buffer);
        pc.channel!.hears("text is no frame");
        pc.channel!.hears(new Uint8Array([4]).buffer);
        await settle();
        expect(t.plugin.made("rtc_frame")).toEqual([
            { cid: "c1", bytes: "010203" },
            { cid: "c1", bytes: "04" },
        ]);
        const order = t.plugin.calls.map((c) => c.method).filter((m) => m.startsWith("rtc_"));
        expect(order).toEqual(["rtc_local", "rtc_open", "rtc_frame", "rtc_frame"]);
    });

    it("gives the connection up where a description has no fingerprint: nothing is called open", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        t.plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
        await settle();
        const pc = t.pcs[0];
        pc.gathers();
        await settle();
        t.plugin.emit("rtc_accept", { cid: "c1", sdp: "v=0\r\n" });
        await settle();
        pc.channel!.opens();
        await settle();
        expect(t.plugin.made("rtc_open")).toEqual([]);
        expect(t.plugin.made("rtc_failed")).toEqual([{ cid: "c1" }]);
        expect(pc.closed).toBe(1);
    });

    it("hands the channel no more than it has room for, and the rest in order when it has", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        const pc = await opened(t);
        const channel = pc.channel!;
        channel.holds = true;
        const frame = "ab".repeat(MAX_FRAME);
        const count = Math.ceil(HIGH_WATER / MAX_FRAME) + 5;
        for (let i = 0; i < count; ++i) t.plugin.emit("rtc_send", { cid: "c1", bytes: i.toString(16).padStart(2, "0") + frame.slice(2) });
        // One more than fits below the mark went; the rest waits.
        const went = channel.sent.length;
        expect(went).toBe(Math.floor(HIGH_WATER / MAX_FRAME) + 1);
        expect(channel.bufferedAmount).toBeGreaterThan(HIGH_WATER);
        channel.bufferedAmount = 0;
        channel.fire("bufferedamountlow");
        expect(channel.sent.length).toBe(count);
        expect(channel.sent.map((f) => f[0])).toEqual(Array.from({ length: count }, (_, i) => i));
        // Bytes for a connection that is not there, or not open yet, go nowhere.
        t.plugin.emit("rtc_send", { cid: "nobody", bytes: "00" });
        expect(channel.sent.length).toBe(count);
    });

    it("says once that a connection ended, by what ended it; one the plugin closed is not told back", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        // The channel closes.
        const first = await opened(t, "c1");
        first.channel!.fire("close");
        first.channel!.fire("error");
        first.connectionState = "failed";
        first.fire("connectionstatechange");
        await settle();
        expect(t.plugin.made("rtc_closed")).toEqual([{ cid: "c1" }]);
        expect(first.closed).toBe(1);
        // The connection is lost.
        const second = await opened(t, "c2");
        second.connectionState = "disconnected";
        second.fire("connectionstatechange");
        await settle();
        expect(t.plugin.made("rtc_closed")).toEqual([{ cid: "c1" }, { cid: "c2" }]);
        // A frame above the cap.
        const third = await opened(t, "c3");
        third.channel!.hears(new ArrayBuffer(MAX_FRAME + 1));
        await settle();
        expect(t.plugin.made("rtc_closed")).toHaveLength(3);
        expect(t.plugin.made("rtc_frame")).toEqual([]);
        // The plugin closes one.
        const fourth = await opened(t, "c4");
        t.plugin.emit("rtc_close", { cid: "c4" });
        fourth.channel!.fire("close");
        await settle();
        expect(fourth.closed).toBe(1);
        expect(t.plugin.made("rtc_closed")).toHaveLength(3);
        expect(t.plugin.made("rtc_failed")).toEqual([]);
    });

    it("says `rtc_failed` for a connection that never opened: a description not taken, or twenty seconds gone", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        t.plugin.emit("rtc_answer", { cid: "c1", account: "bob", device: "00".repeat(16), sdp: "bad" });
        await settle();
        expect(t.plugin.made("rtc_failed")).toEqual([{ cid: "c1" }]);
        t.plugin.emit("rtc_offer", { cid: "c2", account: "bob", device: "00".repeat(16) });
        await settle();
        t.pcs[1].gathers();
        await settle();
        t.plugin.emit("rtc_accept", { cid: "c2", sdp: "bad" });
        await settle();
        expect(t.plugin.made("rtc_failed")).toEqual([{ cid: "c1" }, { cid: "c2" }]);
        t.plugin.emit("rtc_offer", { cid: "c3", account: "bob", device: "00".repeat(16) });
        await settle();
        t.pcs[2].gathers();
        await vi.advanceTimersByTimeAsync(OPEN_MS - 1);
        expect(t.plugin.made("rtc_failed")).toHaveLength(2);
        await vi.advanceTimersByTimeAsync(1);
        expect(t.plugin.made("rtc_failed")).toEqual([{ cid: "c1" }, { cid: "c2" }, { cid: "c3" }]);
        expect(t.pcs[2].closed).toBe(1);
    });

    it("closes every connection when the page goes or the session ends, and hears the plugin no more", async () => {
        const t = made();
        const stop = t.rtc.start(t.plugin, "alice");
        await settle();
        const one = await opened(t, "c1");
        t.leave();
        expect(one.channel!.closed).toBe(1);
        expect(one.closed).toBe(1);
        const two = await opened(t, "c2");
        stop();
        expect(two.closed).toBe(1);
        t.plugin.emit("rtc_offer", { cid: "c3", account: "bob", device: "00".repeat(16) });
        await settle();
        expect(t.pcs).toHaveLength(2);
        expect(t.plugin.made("rtc_closed")).toEqual([]);
    });

    it("asks the dock who is here, of the accounts of the list's conversations of two, and tells the plugin", async () => {
        const t = made({ present: { bob: true, carol: "fail" } });
        t.rtc.start(t.plugin, "alice");
        await settle();
        expect(t.asked).toEqual(["bob", "carol"]);
        expect(t.plugin.made("presence")).toEqual([
            {
                accounts: [
                    { account: "bob", online: true },
                    { account: "carol", online: false },
                ],
            },
        ]);
        expect(t.period()).toBe(PRESENCE_MS);
        await t.turn();
        expect(t.plugin.made("presence")).toHaveLength(2);
        // The plugin's status changed a moment later: not asked again so soon.
        t.plugin.emit("status", {});
        await settle();
        expect(t.plugin.made("presence")).toHaveLength(2);
    });

    it("says how a channel travels once it is open, and tells who draws it", async () => {
        const t = made();
        t.rtc.start(t.plugin, "alice");
        await settle();
        let told = 0;
        t.rtc.subscribe(() => told++);
        expect(t.rtc.route("bob")).toBeNull();
        t.plugin.emit("rtc_offer", { cid: "c1", account: "bob", device: "00".repeat(16) });
        await settle();
        const pc = t.pcs[0];
        pc.stats = [
            { type: "transport", id: "t", selectedCandidatePairId: "p" },
            { type: "candidate-pair", id: "p", localCandidateId: "a", remoteCandidateId: "b" },
            { type: "local-candidate", id: "a", candidateType: "host" },
            { type: "remote-candidate", id: "b", candidateType: "host" },
        ];
        pc.gathers();
        await settle();
        t.plugin.emit("rtc_accept", { cid: "c1", sdp: sdpOf(FP_B) });
        await settle();
        pc.channel!.opens();
        await settle();
        expect(t.rtc.route("bob")).toBe("direct");
        expect(told).toBe(1);
        pc.channel!.fire("close");
        expect(t.rtc.route("bob")).toBeNull();
        expect(told).toBe(2);
    });

    it("passes the call buttons to the plugin, as the module with no carrier does", async () => {
        const t = made();
        await expect(t.rtc.startCall(hex16(1), false)).rejects.toThrow("Chat is still starting.");
        t.rtc.start(t.plugin, "alice");
        await t.rtc.startCall(hex16(1), true);
        expect(t.plugin.made("call_start")).toEqual([{ conv: hex16(1), video: true }]);
    });
});

// THE SEED THAT IS OPEN IS ANOTHER ACCOUNT'S (or the plugin holds none): the plugin answers `locked` to what this
// module tells it on its own. Nobody pressed anything, so nothing is said to anybody: each refusal is heard here.
describe("what the module tells the plugin without a press, where the plugin answers `locked`", () => {
    it("that the introducer is up, and who is here: heard, and asked again at the next turn", async () => {
        const t = made({ present: { bob: true } });
        t.plugin.refuses.set("intro_state", "locked").set("presence", "locked");
        t.rtc.start(t.plugin, "alice");
        await settle();
        expect(await left()).toEqual([]);
        expect(t.plugin.made("intro_state")).toEqual([{ up: true }]);
        expect(t.plugin.made("presence")).toHaveLength(1);
        expect(t.period()).toBe(PRESENCE_MS);
        await t.turn();
        expect(await left()).toEqual([]);
        expect(t.plugin.made("presence")).toHaveLength(2);
    });

    it("whom to ask the dock about: heard, and nobody is asked about", async () => {
        const t = made({ present: { bob: true } });
        t.plugin.refuses.set("conversations", "locked");
        t.rtc.start(t.plugin, "alice");
        await settle();
        expect(await left()).toEqual([]);
        expect(t.plugin.made("conversations")).toHaveLength(1);
        expect(t.asked).toEqual([]);
        expect(t.plugin.made("presence")).toEqual([]);
    });

    it("a connection's description, that its channel is open, and a frame of it: each heard, and the connection is left as it is", async () => {
        const t = made();
        t.plugin.refuses.set("rtc_local", "locked").set("rtc_open", "locked").set("rtc_frame", "locked");
        t.rtc.start(t.plugin, "alice");
        await settle();
        const pc = await opened(t);
        pc.channel!.hears(new Uint8Array([1, 2, 3]).buffer);
        await settle();
        expect(await left()).toEqual([]);
        expect(t.plugin.calls.map((c) => c.method).filter((m) => m.startsWith("rtc_"))).toEqual(["rtc_local", "rtc_open", "rtc_frame"]);
        expect(pc.closed).toBe(0);
    });

    it("that a connection could not be made, and that one ended: each heard", async () => {
        const none = made({ noPc: true });
        none.plugin.refuses.set("rtc_failed", "locked");
        none.rtc.start(none.plugin, "alice");
        await settle();
        none.plugin.emit("rtc_offer", { cid: "c9", account: "bob", device: "00".repeat(16) });
        await settle();
        expect(await left()).toEqual([]);
        expect(none.plugin.made("rtc_failed")).toEqual([{ cid: "c9" }]);

        const t = made();
        t.plugin.refuses.set("rtc_closed", "locked");
        t.rtc.start(t.plugin, "alice");
        await settle();
        const pc = await opened(t);
        pc.channel!.fire("close");
        await settle();
        expect(await left()).toEqual([]);
        expect(t.plugin.made("rtc_closed")).toEqual([{ cid: "c1" }]);
        expect(pc.closed).toBe(1);
    });
});
