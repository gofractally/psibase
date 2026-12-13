// A call's media (./media.ts) over a browser that stands in: what is asked
// of the microphone and the camera and when, what each connection is made
// of, WHEN ANYTHING IS SENT OR HANDED TO THE SCREEN (only after the plugin
// said the connection is verified), and what mute, camera and hang-up do.
import { afterEach, describe, expect, it, vi } from "vitest";

import { FakePlugin, hex16 } from "@/test/fake-plugin";

import { NO_MEDIA, type MediaDeps, mediaCalls, refusalOf } from "./media";
import { type CallLine, type IceServers, MediaRefused, type RtcPlugin } from "./types";

const FP_A = Array.from({ length: 32 }, (_, i) => (i + 1).toString(16).padStart(2, "0").toUpperCase()).join(":");
const FP_B = Array.from({ length: 32 }, (_, i) => (i + 0x41).toString(16).padStart(2, "0").toUpperCase()).join(":");
const hexOf = (fp: string) => fp.replace(/:/g, "").toLowerCase();
const sdpOf = (fp: string) => `v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\ns=-\r\na=fingerprint:sha-256 ${fp}\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\n`;

class Track {
    stopped = false;
    constructor(
        public kind: "audio" | "video",
        public deviceId = "default",
    ) {}
    stop() {
        this.stopped = true;
    }
    getSettings() {
        return { deviceId: this.deviceId };
    }
}
class Stream {
    constructor(public tracks: Track[] = []) {}
    getTracks() {
        return [...this.tracks];
    }
    getAudioTracks() {
        return this.tracks.filter((t) => t.kind === "audio");
    }
    getVideoTracks() {
        return this.tracks.filter((t) => t.kind === "video");
    }
    addTrack(track: Track) {
        this.tracks.push(track);
    }
    removeTrack(track: Track) {
        this.tracks = this.tracks.filter((t) => t !== track);
    }
}
class Sender {
    track: Track | null = null;
    history: (Track | null)[] = [];
    async replaceTrack(track: Track | null) {
        this.track = track;
        this.history.push(track);
    }
}
class Transceiver {
    sender = new Sender();
    receiver: { track: Track };
    constructor(
        kind: "audio" | "video",
        public direction: string,
    ) {
        this.receiver = { track: new Track(kind) };
    }
}
class Pc {
    private heard = new Map<string, Set<(event: unknown) => void>>();
    iceGatheringState = "complete";
    connectionState = "new";
    localDescription: { type: string; sdp: string } | null = null;
    remoteDescription: { type: string; sdp: string } | null = null;
    currentLocalDescription: { type: string; sdp: string } | null = null;
    currentRemoteDescription: { type: string; sdp: string } | null = null;
    transceivers: Transceiver[] = [];
    configs: RTCConfiguration[] = [];
    closed = 0;
    stats: Record<string, unknown>[] = [
        { type: "transport", id: "t", selectedCandidatePairId: "p" },
        { type: "candidate-pair", id: "p", localCandidateId: "a", remoteCandidateId: "b" },
        { type: "local-candidate", id: "a", candidateType: "host" },
        { type: "remote-candidate", id: "b", candidateType: "host" },
    ];
    constructor(
        public config: RTCConfiguration,
        public fp: string,
    ) {}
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
    addTransceiver(kind: "audio" | "video", init: { direction: string }) {
        const made = new Transceiver(kind, init.direction);
        this.transceivers.push(made);
        return made;
    }
    getTransceivers() {
        return this.transceivers;
    }
    async createOffer() {
        return { type: "offer", sdp: sdpOf(this.fp) };
    }
    async createAnswer() {
        return { type: "answer", sdp: sdpOf(this.fp) };
    }
    async setLocalDescription(d: { type: string; sdp: string }) {
        this.localDescription = d;
    }
    async setRemoteDescription(d: { type: string; sdp: string }) {
        this.remoteDescription = d;
        // (An offer brings its two lines: the browser makes the transceivers, receiving only.)
        if (d.type === "offer") this.transceivers = [new Transceiver("audio", "recvonly"), new Transceiver("video", "recvonly")];
    }
    setConfiguration(config: RTCConfiguration) {
        this.configs.push(config);
    }
    async getStats() {
        return new Map(this.stats.map((s) => [s.id, s]));
    }
    close() {
        this.closed++;
        this.connectionState = "closed";
    }
    /** The connection stands, between the descriptions that were applied. */
    connects(remoteFp = FP_B) {
        this.currentLocalDescription = this.localDescription;
        this.currentRemoteDescription = this.remoteDescription ?? { type: "answer", sdp: sdpOf(remoteFp) };
        this.connectionState = "connected";
        this.fire("connectionstatechange");
    }
    /** Something arrives. */
    receives(kind: "audio" | "video") {
        const track = new Track(kind);
        this.fire("track", { track });
        return track;
    }
}

const settle = async () => {
    for (let i = 0; i < 12; i++) await new Promise((done) => setTimeout(done, 0));
};

const CONV = hex16(1);
const made = (more: Partial<MediaDeps> & { cameras?: string[]; fails?: () => unknown; ice?: () => Promise<IceServers> } = {}) => {
    const plugin = new FakePlugin("alice").dm(1, "bob");
    const pcs: Pc[] = [];
    const asked: MediaStreamConstraints[] = [];
    const given: Stream[] = [];
    const cameras = more.cameras ?? ["front"];
    const devices = {
        getUserMedia: async (constraints: MediaStreamConstraints) => {
            asked.push(constraints);
            const fail = more.fails?.();
            if (fail) throw fail;
            const exact = ((constraints.video as MediaTrackConstraints | undefined)?.deviceId as { exact?: string } | undefined)?.exact;
            const stream = new Stream([...(constraints.audio ? [new Track("audio")] : []), ...(constraints.video ? [new Track("video", exact ?? cameras[0])] : [])]);
            given.push(stream);
            return stream as unknown as MediaStream;
        },
        enumerateDevices: async () => [...cameras.map((deviceId) => ({ kind: "videoinput", deviceId, label: deviceId })), { kind: "audiooutput", deviceId: "spk", label: "Speaker" }, { kind: "audiooutput", deviceId: "ear", label: "" }] as MediaDeviceInfo[],
    };
    const calls = mediaCalls({ make: (config) => (pcs.push(new Pc(config, FP_A)), pcs.at(-1) as unknown as RTCPeerConnection), devices, allowed: () => true, canPickOutput: false, stream: () => new Stream() as unknown as MediaStream, ...more });
    const stop = calls.bind(plugin as unknown as RtcPlugin, more.ice ?? (async () => ({ stun: [], turn: [] })));
    let told = 0;
    calls.subscribe(() => told++);
    const info = (call: string, more: Partial<CallLine> = {}): CallLine => ({ call, conv: CONV, group: false, from: "alice", outgoing: true, video: true, state: "connecting", reason: "", verified: false, at_ms: 0, active_ms: 0, audio: true, camera: true, peers: [], ...more });
    const leg = (verified: boolean, id = "l1", account = "bob") => ({ account, device: hex16(9), leg: id, state: "active" as const, verified, audio: true, video: true });
    return { plugin, pcs, asked, given, calls, stop, info, leg, told: () => told };
};

/** alice calls, the connection is made and stands: everything up to (not including) the plugin's word on it. */
const connected = async (t: ReturnType<typeof made>, video = true) => {
    const call = await t.calls.startCall(CONV, video);
    t.plugin.emit("call_offer", { call, leg: "l1", account: "bob" });
    await settle();
    t.plugin.emit("call_accept", { call, leg: "l1", sdp: sdpOf(FP_B) });
    await settle();
    t.pcs[0].connects();
    await settle();
    return call;
};

afterEach(() => void vi.useRealTimers());

describe("asking for the microphone and the camera", () => {
    it("asks first, and only then tells the plugin: audio for a voice call, both for a video call", async () => {
        const t = made();
        const order: string[] = [];
        const call = t.plugin.call.bind(t.plugin);
        t.plugin.call = ((method: never, args: never) => (order.push(method), call(method, args))) as typeof t.plugin.call;
        const get = t.calls.startCall(CONV, false);
        expect(order).toEqual([]);
        await get;
        expect(t.asked).toHaveLength(1);
        expect(t.asked[0].video).toBe(false);
        expect(t.asked[0].audio).toMatchObject({ echoCancellation: true });
        expect(order).toEqual(["call_start"]);
        const u = made();
        await u.calls.startCall(CONV, true);
        expect(u.asked[0].video).toBeTruthy();
    });

    it.each([
        ["NotAllowedError", "denied"],
        ["SecurityError", "denied"],
        ["NotFoundError", "none"],
        ["OverconstrainedError", "none"],
        ["NotReadableError", "in-use"],
        ["AbortError", "in-use"],
        ["TypeError", "unsupported"],
    ])("types the browser's refusal %s as %s, and the plugin is told nothing", async (name, kind) => {
        const t = made({ fails: () => Object.assign(new Error("no"), { name }) });
        const refused = await t.calls.startCall(CONV, true).catch((e) => e);
        expect(refused).toBeInstanceOf(MediaRefused);
        expect([refused.kind, refused.video]).toEqual([kind, true]);
        expect(t.plugin.made("call_start")).toEqual([]);
        expect((await t.calls.accept(hex16(5), false).catch((e) => e)).kind).toBe(kind);
        expect(t.plugin.made("call_accept")).toEqual([]);
        expect(t.calls.media(hex16(5))).toEqual(NO_MEDIA);
        expect(refusalOf({ name }, false).kind).toBe(kind);
    });

    it("says blocked, without asking the browser, where the frame may not use them (the account's setting in Home)", async () => {
        const t = made({ allowed: (feature) => feature !== "camera" });
        expect((await t.calls.startCall(CONV, true).catch((e) => e)).kind).toBe("blocked");
        expect(t.asked).toEqual([]);
        // (The microphone alone is allowed: a voice call goes on.)
        await t.calls.startCall(CONV, false);
        expect(t.plugin.made("call_start")).toEqual([{ conv: CONV, video: false }]);
        const none = made({ devices: undefined });
        expect((await none.calls.startCall(CONV, false).catch((e) => e)).kind).toBe("unsupported");
    });

    it("releases what it had when the plugin refuses the call", async () => {
        const t = made();
        t.plugin.built = false;
        await expect(t.calls.startCall(CONV, true)).rejects.toThrow("not built yet");
        expect(t.given[0].tracks.every((track) => track.stopped)).toBe(true);
    });
});

describe("a connection of a call", () => {
    it("is offered with a sound and a picture line that carry NO track, and its description goes to the plugin whole", async () => {
        const t = made();
        const call = await t.calls.startCall(CONV, false);
        t.plugin.emit("call_offer", { call, leg: "l1", account: "bob" });
        await settle();
        const pc = t.pcs[0];
        expect(pc.config).toEqual({ iceServers: [] });
        expect(pc.transceivers.map((tr) => [tr.receiver.track.kind, tr.direction, tr.sender.track])).toEqual([["audio", "sendrecv", null], ["video", "sendrecv", null]]);
        expect(t.plugin.made("call_local")).toEqual([{ call, leg: "l1", sdp: sdpOf(FP_A) }]);
        // (One request for the media: what the press had is what the connection uses.)
        expect(t.asked).toHaveLength(1);
    });

    it("answers an offer with both lines turned to send and receive, still with no track", async () => {
        const t = made();
        await t.calls.accept(hex16(7), true);
        expect(t.plugin.made("call_accept")).toEqual([{ call: hex16(7), video: true }]);
        t.plugin.emit("call_answer", { call: hex16(7), leg: "l1", account: "bob", sdp: sdpOf(FP_B) });
        await settle();
        const pc = t.pcs[0];
        expect(pc.remoteDescription).toEqual({ type: "offer", sdp: sdpOf(FP_B) });
        expect(pc.transceivers.map((tr) => [tr.direction, tr.sender.track])).toEqual([["sendrecv", null], ["sendrecv", null]]);
        expect(t.plugin.made("call_local")).toEqual([{ call: hex16(7), leg: "l1", sdp: sdpOf(FP_A) }]);
    });

    it("SENDS NOTHING AND SHOWS NOTHING until the plugin says the connection is verified; it is told the fingerprints of the descriptions in use", async () => {
        const t = made();
        const call = await connected(t);
        const pc = t.pcs[0];
        expect(t.plugin.made("call_connected")).toEqual([{ call, leg: "l1", fp_local: hexOf(FP_A), fp_remote: hexOf(FP_B) }]);
        pc.receives("audio");
        pc.receives("video");
        // Connected, and media arriving: nothing is on the senders, and the screen is handed nothing.
        expect(pc.transceivers.map((tr) => tr.sender.history)).toEqual([[], []]);
        expect(t.calls.media(call).remote).toEqual([]);
        // The plugin's word that says nothing of this connection changes nothing.
        t.plugin.emit("call", { info: t.info(call, { peers: [t.leg(false)] }) });
        await settle();
        expect(pc.transceivers.map((tr) => tr.sender.history)).toEqual([[], []]);
        expect(t.calls.media(call).remote).toEqual([]);
        // VERIFIED: the microphone and the camera go on, and what arrives is handed over.
        t.plugin.emit("call", { info: t.info(call, { state: "active", verified: true, peers: [t.leg(true)] }) });
        await settle();
        expect(pc.transceivers.map((tr) => tr.sender.track?.kind)).toEqual(["audio", "video"]);
        const media = t.calls.media(call);
        expect(media.remote.map((r) => [r.leg, r.account, (r.stream as unknown as Stream).tracks.map((x) => x.kind)])).toEqual([["l1", "bob", ["audio", "video"]]]);
        expect([media.route, media.relayFrom, media.camera, media.muted, media.relay]).toEqual(["direct", null, true, false, null]);
    });

    it("a connection the plugin refuses (the fingerprints are not what was signed) is closed having sent and shown nothing", async () => {
        const t = made();
        const call = await connected(t);
        const pc = t.pcs[0];
        pc.receives("audio");
        t.plugin.emit("call_close", { call, leg: "l1" });
        t.plugin.emit("call", { info: t.info(call, { state: "ended", reason: "unverified" }) });
        await settle();
        expect(pc.closed).toBe(1);
        expect(pc.transceivers.map((tr) => tr.sender.history)).toEqual([[], []]);
        expect(t.calls.media(call)).toEqual(NO_MEDIA);
        // (The microphone and the camera are released.)
        expect(t.given[0].tracks.every((track) => track.stopped)).toBe(true);
        expect(t.plugin.made("call_lost")).toEqual([]);
    });

    it("a description with no fingerprint never reaches `call_connected`: the connection is given up", async () => {
        const t = made();
        const call = await t.calls.startCall(CONV, false);
        t.plugin.emit("call_offer", { call, leg: "l1", account: "bob" });
        await settle();
        t.pcs[0].remoteDescription = { type: "answer", sdp: "v=0\r\n" };
        t.pcs[0].connects();
        await settle();
        expect(t.plugin.made("call_connected")).toEqual([]);
        expect(t.plugin.made("call_lost")).toEqual([{ call, leg: "l1" }]);
        expect(t.pcs[0].closed).toBe(1);
    });

    it("tells the plugin when a connection fails", async () => {
        const t = made();
        const call = await connected(t);
        t.pcs[0].connectionState = "failed";
        t.pcs[0].fire("connectionstatechange");
        await settle();
        expect(t.plugin.made("call_lost")).toEqual([{ call, leg: "l1" }]);
    });
});

describe("in a call", () => {
    const verified = async (t: ReturnType<typeof made>, video = true) => {
        const call = await connected(t, video);
        t.plugin.emit("call", { info: t.info(call, { state: "active", verified: true, peers: [t.leg(true)] }) });
        await settle();
        return call;
    };

    it("mute takes the microphone off the connection and says so; unmute puts it back", async () => {
        const t = made();
        const call = await verified(t);
        const audio = t.pcs[0].transceivers[0].sender;
        t.calls.setMuted(call, true);
        await settle();
        expect(audio.track).toBeNull();
        expect(t.calls.media(call).muted).toBe(true);
        expect(t.plugin.made("call_media").at(-1)).toEqual({ call, audio: false, video: true });
        t.calls.setMuted(call, false);
        await settle();
        expect(audio.track?.kind).toBe("audio");
        expect(t.plugin.made("call_media").at(-1)).toEqual({ call, audio: true, video: true });
    });

    it("camera off takes the picture off and releases the camera; camera on in a voice call asks for it and sends it with no new description", async () => {
        const t = made();
        const call = await verified(t, false);
        const video = t.pcs[0].transceivers[1].sender;
        expect(video.track).toBeNull();
        expect(t.calls.media(call).camera).toBe(false);
        const locals = t.plugin.made("call_local").length;
        await t.calls.setCamera(call, true);
        await settle();
        expect(t.asked.at(-1)).toMatchObject({ video: { width: { ideal: 1280 } } });
        expect(t.asked.at(-1)!.audio).toBeUndefined();
        expect(video.track?.kind).toBe("video");
        expect(t.calls.media(call).camera).toBe(true);
        expect(t.plugin.made("call_media").at(-1)).toEqual({ call, audio: true, video: true });
        const camera = video.track!;
        await t.calls.setCamera(call, false);
        await settle();
        expect(video.track).toBeNull();
        expect(camera.stopped).toBe(true);
        expect(t.plugin.made("call_media").at(-1)).toEqual({ call, audio: true, video: false });
        // NO RENEGOTIATION: nothing new was made to sign.
        expect(t.plugin.made("call_local")).toHaveLength(locals);
        expect(t.pcs).toHaveLength(1);
    });

    it("a camera that is refused mid-call is the typed refusal, and the call goes on as it was", async () => {
        const fail: { now?: unknown } = {};
        const t = made({ fails: () => fail.now });
        const call = await verified(t, false);
        fail.now = Object.assign(new Error("no"), { name: "NotAllowedError" });
        expect((await t.calls.setCamera(call, true).catch((e) => e)).kind).toBe("denied");
        expect(t.calls.media(call).camera).toBe(false);
        expect(t.pcs[0].closed).toBe(0);
    });

    it("says how many cameras there are, and flips to the next one only where there is more than one", async () => {
        const one = made();
        const a = await verified(one);
        expect(one.calls.media(a).cameras).toBe(1);
        await one.calls.switchCamera(a);
        expect(one.asked).toHaveLength(1);
        const two = made({ cameras: ["front", "back"] });
        const b = await verified(two);
        expect(two.calls.media(b).cameras).toBe(2);
        await two.calls.switchCamera(b);
        await settle();
        expect(two.asked.at(-1)!.video).toMatchObject({ deviceId: { exact: "back" } });
        expect(two.pcs[0].transceivers[1].sender.track?.deviceId).toBe("back");
        await two.calls.switchCamera(b);
        expect(two.asked.at(-1)!.video).toMatchObject({ deviceId: { exact: "front" } });
    });

    it("offers where the sound goes only where the browser lets a page choose", async () => {
        const without = made();
        const a = await verified(without);
        expect(without.calls.media(a).outputs).toEqual([]);
        without.calls.setOutput(a, "spk");
        expect(without.calls.media(a).output).toBe("");
        const withIt = made({ canPickOutput: true });
        const b = await verified(withIt);
        expect(withIt.calls.media(b).outputs).toEqual([{ id: "spk", label: "Speaker" }, { id: "ear", label: "Output 2" }]);
        withIt.calls.setOutput(b, "ear");
        expect(withIt.calls.media(b).output).toBe("ear");
        withIt.calls.setOutput(b, "nowhere");
        expect(withIt.calls.media(b).output).toBe("ear");
    });

    it("hang-up tells the plugin, closes every connection and releases the microphone and the camera", async () => {
        const t = made();
        const call = await verified(t);
        await t.calls.hangup(call);
        expect(t.plugin.made("call_hangup")).toEqual([{ call }]);
        expect(t.pcs[0].closed).toBe(1);
        expect(t.given[0].tracks.every((track) => track.stopped)).toBe(true);
        expect(t.calls.media(call)).toEqual(NO_MEDIA);
    });

    it("a group call has a connection for each of the others, each sent to only once it is verified; one leaving leaves the rest", async () => {
        const t = made();
        const call = await t.calls.startCall(CONV, true);
        t.plugin.emit("call_offer", { call, leg: "l1", account: "bob" });
        t.plugin.emit("call_offer", { call, leg: "l2", account: "carol" });
        await settle();
        expect(t.pcs).toHaveLength(2);
        expect(t.asked).toHaveLength(1);
        for (const [i, leg] of ["l1", "l2"].entries()) {
            t.plugin.emit("call_accept", { call, leg, sdp: sdpOf(FP_B) });
            await settle();
            t.pcs[i].connects();
        }
        await settle();
        t.plugin.emit("call", { info: t.info(call, { state: "active", peers: [t.leg(true, "l1", "bob"), t.leg(false, "l2", "carol")] }) });
        await settle();
        expect(t.pcs.map((pc) => pc.transceivers[0].sender.track?.kind)).toEqual(["audio", undefined]);
        expect(t.calls.media(call).remote.map((r) => r.account)).toEqual(["bob"]);
        t.plugin.emit("call", { info: t.info(call, { state: "active", verified: true, peers: [t.leg(true, "l1", "bob"), t.leg(true, "l2", "carol")] }) });
        await settle();
        expect(t.calls.media(call).remote.map((r) => r.account)).toEqual(["bob", "carol"]);
        t.plugin.emit("call_close", { call, leg: "l1" });
        await settle();
        expect(t.pcs.map((pc) => pc.closed)).toEqual([1, 0]);
        expect(t.calls.media(call).remote.map((r) => r.account)).toEqual(["carol"]);
        expect(t.given[0].tracks.some((track) => track.stopped)).toBe(false);
    });

    it("stopping the module closes everything", async () => {
        const t = made();
        await verified(t);
        t.stop();
        expect(t.pcs[0].closed).toBe(1);
        expect(t.given[0].tracks.every((track) => track.stopped)).toBe(true);
    });
});

describe("the ICE list of a call", () => {
    it("is asked for at the start of every call, not kept from the one before", async () => {
        let asked = 0;
        const t = made({ ice: async () => (asked++, { stun: [], turn: [] }) });
        const a = await t.calls.startCall(CONV, false);
        expect(asked).toBe(1);
        await t.calls.hangup(a);
        await t.calls.startCall(CONV, false);
        expect(asked).toBe(2);
    });

    it.each(["no-host", "no-allowance", "host-unreachable"] as const)("on the host's %s the call goes on with the devices' own addresses, and its media says which failure", async (code) => {
        const t = made({ ice: async () => ({ stun: [], turn: [], hostFailure: code }) });
        const call = await connected(t);
        expect(t.pcs[0].config).toEqual({ iceServers: [] });
        expect(t.calls.media(call).relay).toBe(code);
        expect(t.calls.media(call).allowanceUsed).toBe(code === "no-allowance");
        expect(t.plugin.made("call_connected")).toHaveLength(1);
    });

    it("says nothing of the host's failure where the person's own relay holds, and says whose relay carries the call", async () => {
        const t = made({ ice: async () => ({ stun: [], turn: [{ urls: "turn:127.0.0.1:3478", username: "", credential: "", expires: 0, from: "own" }], hostFailure: "no-host" }) });
        const call = await t.calls.startCall(CONV, false);
        t.plugin.emit("call_offer", { call, leg: "l1", account: "bob" });
        await settle();
        t.pcs[0].stats = [
            { type: "transport", id: "t", selectedCandidatePairId: "p" },
            { type: "candidate-pair", id: "p", localCandidateId: "a", remoteCandidateId: "b" },
            { type: "local-candidate", id: "a", candidateType: "relay", url: "turn:127.0.0.1:3478" },
            { type: "remote-candidate", id: "b", candidateType: "host" },
        ];
        t.plugin.emit("call_accept", { call, leg: "l1", sdp: sdpOf(FP_B) });
        await settle();
        t.pcs[0].connects();
        await settle();
        t.plugin.emit("call", { info: t.info(call, { state: "active", verified: true, peers: [t.leg(true)] }) });
        await settle();
        const media = t.calls.media(call);
        expect([media.relay, media.route, media.relayFrom]).toEqual([null, "relayed", "own"]);
    });

    it("relay only with no relay server: the call is NOT attempted, typed; the media is released and the plugin told nothing", async () => {
        const t = made({ ice: async () => ({ stun: [], turn: [], relayOnly: true }) });
        const refused = await t.calls.startCall(CONV, true).catch((e) => e);
        expect(refused).toBeInstanceOf(MediaRefused);
        expect(refused.kind).toBe("no-relay");
        expect(t.given[0].tracks.every((track) => track.stopped)).toBe(true);
        expect((await t.calls.accept(hex16(5), false).catch((e) => e)).kind).toBe("no-relay");
        expect(t.plugin.made("call_start").length + t.plugin.made("call_accept").length).toBe(0);
        expect(t.pcs).toEqual([]);
    });

    it("relay only with a relay makes the connection with the relay policy", async () => {
        const t = made({ ice: async () => ({ stun: [], turn: [{ urls: "turn:127.0.0.1:3478", username: "", credential: "", expires: 0, from: "own" }], relayOnly: true }) });
        await connected(t);
        expect(t.pcs[0].config.iceTransportPolicy).toBe("relay");
    });

    it("a refreshed list is put on every connection of the call", async () => {
        vi.useFakeTimers({ toFake: ["Date"], now: 1_800_000_000_000 });
        const real = setTimeout;
        const waits: { ms: number; run: () => void }[] = [];
        vi.stubGlobal("setTimeout", ((run: () => void, ms = 0) => (ms >= 1000 ? (waits.push({ ms, run }), 0) : real(run, ms))) as unknown as typeof setTimeout);
        try {
            let n = 0;
            const t = made({ ice: async () => ({ stun: [], turn: [{ urls: "turn:relay.host.example", username: `u${++n}`, credential: "c", expires: 1_800_000_000 + 600, refreshAt: 1_800_000_000 + 540, from: "host" }] }) });
            await connected(t);
            expect(t.pcs[0].config.iceServers?.[0]).toMatchObject({ username: "u1" });
            const refresh = waits.find((w) => w.ms === 540_000)!;
            expect(refresh).toBeTruthy();
            refresh.run();
            await settle();
            expect(t.pcs[0].configs.map((c) => c.iceServers?.[0])).toMatchObject([{ username: "u2" }]);
        } finally {
            vi.unstubAllGlobals();
        }
    });
});
