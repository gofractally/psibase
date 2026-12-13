// A CALL'S MEDIA (./types.ts; ../../../DESIGN.md, "Calls"). It does what
// only a browser can and decides nothing:
//
//   - THE MICROPHONE AND THE CAMERA ARE ASKED FOR FIRST, in the press that
//     starts or accepts a call. Where they cannot be had the press rejects
//     with a typed `MediaRefused` and the plugin was told nothing: no call
//     is started half-way;
//   - the plugin says `call_offer` / `call_answer` / `call_accept` and this
//     makes ONE RTCPeerConnection FOR EACH PAIR of the call (a "leg"), with
//     a sound and a picture transceiver that carry NO TRACK yet, and the
//     offer or the answer with its candidates in it (non-trickle), which the
//     plugin signs, seals and sends (`call_local`);
//   - when a connection stands, the plugin is told the two DTLS
//     fingerprints OF THE DESCRIPTIONS IT USES (`call_connected`), and
//     compares them with what the two accounts signed. ONLY WHEN THE PLUGIN
//     SAYS THAT LEG IS VERIFIED (its `call` event) are the microphone and
//     the camera put on the connection and is what arrives handed to the
//     screen. A connection the plugin refuses is closed (`call_close`)
//     having sent and played nothing;
//   - mute takes the microphone's track off every connection (nothing of
//     it is sent); camera off takes the camera's track off and releases the
//     camera; camera on, or an audio call made a video call, puts a track
//     on the transceiver that was negotiated from the start: NO
//     RENEGOTIATION, so nothing new has to be signed mid-call;
//   - the ICE servers are asked for AT THE START OF EVERY CALL through the
//     one function there is for it (./ice.ts: the dock's word today, and
//     nobody else's), and again before a credential expires: the new list
//     is put on every connection of the call (`setConfiguration`) and is
//     what a connection made later starts with. AN ICE RESTART IS NOT
//     BUILT: a new description would have to be signed and sent, and no
//     signal for that exists.
import { type Hex } from "@/plugin";

import { type IceKeeper, type IceList, type IceSource, iceFor, iceKeeper, relayOf } from "./ice";
import { fingerprintOf, fitted, gathered, pairOf, statsOf } from "./sdp";
import { type CallLine, type CallMedia, type CallRoute, MediaRefused, type Rtc, type RtcPlugin } from "./types";

/** What is asked of the microphone and of the camera. */
export const AUDIO: MediaTrackConstraints = { echoCancellation: true, noiseSuppression: true, autoGainControl: true };
export const VIDEO: MediaTrackConstraints = { width: { ideal: 1280 }, height: { ideal: 720 } };

export type MediaDeps = {
    make: (config: RTCConfiguration) => RTCPeerConnection;
    /** `navigator.mediaDevices`; undefined where the browser has none here. */
    devices?: Pick<MediaDevices, "getUserMedia" | "enumerateDevices"> | undefined;
    /** Whether the frame this page is in may use the feature at all (its Permissions Policy); undefined: not known. */
    allowed?: (feature: "microphone" | "camera") => boolean | undefined;
    /** Whether a page can choose where sound is played here (`HTMLMediaElement.setSinkId`). */
    canPickOutput?: boolean;
    /** An empty stream. */
    stream?: () => MediaStream;
};

/** The calls' part of an rtc module, and how it is given the plugin and the servers. */
export type CallsPart = Pick<Rtc, "startCall" | "accept" | "decline" | "hangup" | "setMuted" | "setCamera" | "switchCamera" | "setOutput" | "media" | "subscribe"> & {
    /** Hears the plugin's `call*` events from now. Returns how to stop (every connection closes, the media is released). */
    bind(plugin: RtcPlugin, ice: IceSource): () => void;
    /** Tells the listeners: something they draw changed. */
    told(): void;
};

export const NO_MEDIA: CallMedia = { muted: false, camera: false, route: null, relayFrom: null, relay: null, allowanceUsed: false, cameras: 0, outputs: [], output: "", self: null, remote: [] };

/** Whether the frame may use a feature, by the document's Permissions Policy where the browser tells. */
export const framePolicy = (feature: "microphone" | "camera"): boolean | undefined => {
    const policy = (document as unknown as { featurePolicy?: { allowsFeature?: (feature: string) => boolean } }).featurePolicy;
    return typeof policy?.allowsFeature === "function" ? policy.allowsFeature(feature) : undefined;
};

/** Why `getUserMedia` refused, typed. */
export const refusalOf = (error: unknown, video: boolean): MediaRefused => {
    const name = (error as { name?: unknown } | null)?.name;
    if (name === "NotFoundError" || name === "OverconstrainedError" || name === "DevicesNotFoundError") return new MediaRefused("none", video);
    if (name === "NotReadableError" || name === "AbortError" || name === "TrackStartError") return new MediaRefused("in-use", video);
    if (name === "TypeError" || name === "NotSupportedError") return new MediaRefused("unsupported", video);
    return new MediaRefused("denied", video);
};

type Leg = {
    leg: string;
    account: string;
    pc: RTCPeerConnection;
    remote: MediaStream;
    audio?: RTCRtpSender;
    video?: RTCRtpSender;
    /** The plugin was told the connection stands; it said the connection is verified. */
    said: boolean;
    verified: boolean;
    over: boolean;
    route: CallRoute;
    relayFrom: CallMedia["relayFrom"];
};

type Live = {
    call: Hex;
    local: MediaStream;
    muted: boolean;
    camera: boolean;
    legs: Map<string, Leg>;
    cameras: number;
    outputs: { id: string; label: string }[];
    output: string;
    /** The call's ICE list, kept fresh; why it has none from the host. */
    ice: IceKeeper;
    relay: CallMedia["relay"];
    allowanceUsed: boolean;
};

export const mediaCalls = (given: MediaDeps): CallsPart => {
    const deps = {
        devices: typeof navigator !== "undefined" ? navigator.mediaDevices : undefined,
        allowed: framePolicy,
        canPickOutput: typeof HTMLMediaElement !== "undefined" && typeof (HTMLMediaElement.prototype as unknown as { setSinkId?: unknown }).setSinkId === "function",
        stream: () => new MediaStream(),
        ...given,
    };
    let plugin: RtcPlugin | undefined;
    let ice: IceSource = async () => ({ stun: [], turn: [] });
    const lives = new Map<Hex, Live>();
    const making = new Map<Hex, Promise<Live>>();
    const infos = new Map<Hex, CallLine>();
    /** The media had for a call whose id the plugin has not answered yet. */
    let pending: MediaStream | undefined;
    let pendingList: IceList | undefined;
    const listeners = new Set<() => void>();
    const quiet = () => undefined;
    const told = () => {
        for (const listener of [...listeners]) listener();
    };
    const need = () => {
        if (!plugin) throw new Error("Chat is still starting.");
        return plugin;
    };

    const release = (stream: MediaStream | undefined) => stream?.getTracks().forEach((track) => track.stop());

    /** THE MICROPHONE (AND THE CAMERA), or a typed refusal. */
    const acquire = async (video: boolean): Promise<MediaStream> => {
        const devices = deps.devices;
        if (!devices || typeof devices.getUserMedia !== "function") throw new MediaRefused("unsupported", video);
        const features = video ? (["microphone", "camera"] as const) : (["microphone"] as const);
        if (features.some((feature) => deps.allowed(feature) === false)) throw new MediaRefused("blocked", video);
        try {
            return await devices.getUserMedia({ audio: AUDIO, video: video ? VIDEO : false });
        } catch (error) {
            throw refusalOf(error, video);
        }
    };

    /**
     * THE CALL'S ICE LIST, asked in the press after the media was had. "Relay only" with no relay server: no
     * connection could be made, so the call is not attempted (the media is released, the plugin told nothing).
     */
    const listed = async (local: MediaStream, video: boolean): Promise<IceList> => {
        const list = await iceFor(ice);
        if (!list.blocked) return list;
        release(local);
        throw new MediaRefused("no-relay", video);
    };

    /** What the device has, once it may be asked: how many cameras, and where sound can go. */
    const look = async (live: Live) => {
        try {
            const all = (await deps.devices?.enumerateDevices()) ?? [];
            live.cameras = all.filter((device) => device.kind === "videoinput").length;
            live.outputs = deps.canPickOutput ? all.filter((device) => device.kind === "audiooutput" && device.deviceId).map((device, at) => ({ id: device.deviceId, label: device.label || `Output ${at + 1}` })) : [];
            told();
        } catch {
            // Nothing is offered that is not known.
        }
    };

    /** Why a call has no relay at all (said on its screen): the host's failure, where the person's own servers give none either. */
    const noRelay = (list: IceList) => (list.relay ? null : list.failure);
    const made = (call: Hex, local: MediaStream, first?: IceList): Live => {
        // THE ICE LIST IS ASKED FOR AT THE START OF THIS CALL (`first`: the press asked already), and kept fresh while it lasts.
        const keeper = iceKeeper(ice, (list) => {
            live.relay = noRelay(list);
            live.allowanceUsed = list.failure === "no-allowance";
            for (const leg of live.legs.values()) {
                try {
                    leg.pc.setConfiguration(list.config);
                } catch {
                    // The connection goes on with what it has.
                }
            }
            told();
        }, first);
        const live: Live = { call, local, muted: false, camera: local.getVideoTracks().length > 0, legs: new Map(), cameras: 0, outputs: [], output: "", ice: keeper, relay: null, allowanceUsed: false };
        void keeper.list().then((list) => {
            live.relay = noRelay(list);
            live.allowanceUsed = list.failure === "no-allowance";
            if (list.failure) told();
        });
        lives.set(call, live);
        void look(live);
        told();
        return live;
    };

    /** The media of a call: what was had for it in the press, or (a call the plugin answered by itself) had now. */
    const liveFor = (call: Hex): Promise<Live> => {
        const live = lives.get(call);
        if (live) return Promise.resolve(live);
        const waits = making.get(call);
        if (waits) return waits;
        const held = pending;
        pending = undefined;
        const first = pendingList;
        pendingList = undefined;
        const make = (held ? Promise.resolve(held) : acquire(infos.get(call)?.camera ?? false)).then((local) => made(call, local, held ? first : undefined)).finally(() => making.delete(call));
        making.set(call, make);
        return make;
    };

    const track = (live: Live, kind: "audio" | "video") => (kind === "audio" ? live.local.getAudioTracks()[0] : live.local.getVideoTracks()[0]) ?? null;

    /** WHAT A VERIFIED CONNECTION IS SENT: the microphone unless muted, the camera while it is on. Never before. */
    const send = (live: Live, leg: Leg) => {
        if (!leg.verified || leg.over) return;
        void leg.audio?.replaceTrack(live.muted ? null : track(live, "audio")).catch(quiet);
        void leg.video?.replaceTrack(live.camera ? track(live, "video") : null).catch(quiet);
    };

    const close = (live: Live, leg: Leg, tell: boolean) => {
        if (leg.over) return;
        leg.over = true;
        if (live.legs.get(leg.leg) === leg) live.legs.delete(leg.leg);
        try {
            leg.pc.close();
        } catch {
            // It is over either way.
        }
        if (tell) void plugin?.call("call_lost", { call: live.call, leg: leg.leg }).catch(quiet);
        told();
    };

    const end = (call: Hex) => {
        const live = lives.get(call);
        if (!live) return;
        lives.delete(call);
        live.ice.stop();
        [...live.legs.values()].forEach((leg) => close(live, leg, false));
        release(live.local);
        told();
    };

    const begin = async (call: Hex, id: string, account: string, offer: string | null) => {
        const p = plugin;
        if (!p) return;
        const lost = () => void p.call("call_lost", { call, leg: id }).catch(quiet);
        let live: Live;
        let pc: RTCPeerConnection;
        let list: IceList;
        try {
            live = await liveFor(call);
            list = await live.ice.list();
            // ("Relay only" and no relay: nothing is attempted blind.)
            if (list.blocked) return lost();
            pc = deps.make(list.config);
        } catch {
            return lost();
        }
        if (lives.get(call) !== live) {
            pc.close();
            return;
        }
        const leg: Leg = { leg: id, account, pc, remote: deps.stream(), said: false, verified: false, over: false, route: null, relayFrom: null };
        live.legs.set(id, leg);
        pc.addEventListener("track", (event) => {
            const got = (event as RTCTrackEvent).track;
            if (!leg.remote.getTracks().includes(got)) leg.remote.addTrack(got);
            if (leg.verified) told();
        });
        pc.addEventListener("connectionstatechange", () => {
            if (leg.over) return;
            if (pc.connectionState === "connected" && !leg.said) {
                // (Of the descriptions IN USE: what was applied, never what was meant to be.)
                const mine = fingerprintOf((pc.currentLocalDescription ?? pc.localDescription)?.sdp);
                const theirs = fingerprintOf((pc.currentRemoteDescription ?? pc.remoteDescription)?.sdp);
                if (!mine || !theirs) return close(live, leg, true);
                leg.said = true;
                void p.call("call_connected", { call, leg: id, fp_local: mine, fp_remote: theirs }).catch(() => close(live, leg, true));
            } else if (pc.connectionState === "failed" || pc.connectionState === "closed") close(live, leg, true);
        });
        try {
            if (offer === null) {
                // Both from the start, with no track: an audio call becomes a video call with no new description.
                leg.audio = pc.addTransceiver("audio", { direction: "sendrecv" }).sender;
                leg.video = pc.addTransceiver("video", { direction: "sendrecv" }).sender;
                await pc.setLocalDescription(await pc.createOffer());
            } else {
                await pc.setRemoteDescription({ type: "offer", sdp: offer });
                for (const transceiver of pc.getTransceivers()) {
                    const kind = transceiver.receiver.track.kind;
                    if (kind === "audio" && !leg.audio) leg.audio = transceiver.sender;
                    else if (kind === "video" && !leg.video) leg.video = transceiver.sender;
                    else continue;
                    transceiver.direction = "sendrecv";
                }
                await pc.setLocalDescription(await pc.createAnswer());
            }
            await gathered(pc);
            const whole = pc.localDescription?.sdp;
            if (!whole || leg.over) return close(live, leg, true);
            await p.call("call_local", { call, leg: id, sdp: fitted(whole) });
        } catch {
            close(live, leg, true);
        }
    };

    /** The plugin's word about a call: which connections are verified, and that it ended. */
    const heard = (info: CallLine) => {
        infos.set(info.call, info);
        if (info.state === "ended") {
            infos.delete(info.call);
            return end(info.call);
        }
        const live = lives.get(info.call);
        if (!live) return;
        for (const peer of info.peers) {
            const leg = live.legs.get(peer.leg);
            if (!leg || leg.verified || !peer.verified) continue;
            leg.verified = true;
            send(live, leg);
            // (How it travels, and through whose relay: the connection's own statistics.)
            void statsOf(leg.pc)
                .then(async (stats) => {
                    const pair = pairOf(stats);
                    if (leg.over || !pair) return;
                    leg.route = pair.local.candidateType === "relay" || pair.remote.candidateType === "relay" ? "relayed" : "direct";
                    leg.relayFrom = relayOf(stats, (await live.ice.list()).turn);
                    told();
                })
                .catch(quiet);
        }
        told();
    };

    const say = (live: Live) => void plugin?.call("call_media", { call: live.call, audio: !live.muted, video: live.camera }).catch(quiet);

    /** A camera: that one, or the device's default. */
    const camera = async (deviceId?: string): Promise<MediaStreamTrack> => {
        const devices = deps.devices;
        if (!devices || typeof devices.getUserMedia !== "function") throw new MediaRefused("unsupported", true);
        if (deps.allowed("camera") === false) throw new MediaRefused("blocked", true);
        try {
            const stream = await devices.getUserMedia({ video: deviceId ? { ...VIDEO, deviceId: { exact: deviceId } } : VIDEO });
            const got = stream.getVideoTracks()[0];
            if (!got) throw new MediaRefused("none", true);
            return got;
        } catch (error) {
            throw error instanceof MediaRefused ? error : refusalOf(error, true);
        }
    };

    const setVideo = (live: Live, next: MediaStreamTrack | null) => {
        for (const old of live.local.getVideoTracks()) {
            live.local.removeTrack(old);
            old.stop();
        }
        if (next) live.local.addTrack(next);
        live.camera = next !== null;
        live.legs.forEach((leg) => send(live, leg));
        say(live);
        told();
    };

    return {
        told,
        bind(to, servers) {
            plugin = to;
            ice = servers;
            const stops = [
                to.on("call", ({ info }) => heard(info)),
                to.on("call_offer", ({ call, leg, account }) => void begin(call, leg, account, null)),
                to.on("call_answer", ({ call, leg, account, sdp }) => void begin(call, leg, account, sdp)),
                to.on("call_accept", ({ call, leg, sdp }) => {
                    const live = lives.get(call);
                    const held = live?.legs.get(leg);
                    if (live && held) held.pc.setRemoteDescription({ type: "answer", sdp }).catch(() => close(live, held, true));
                }),
                to.on("call_close", ({ call, leg }) => {
                    const live = lives.get(call);
                    const held = live?.legs.get(leg);
                    if (live && held) close(live, held, false);
                }),
            ];
            return () => {
                stops.forEach((stop) => stop());
                [...lives.keys()].forEach(end);
                release(pending);
                pending = undefined;
                infos.clear();
                plugin = undefined;
            };
        },
        async startCall(conv, video) {
            const p = need();
            const local = await acquire(video);
            const list = await listed(local, video);
            release(pending);
            pending = local;
            pendingList = list;
            try {
                const call = await p.call("call_start", { conv, video });
                await liveFor(call);
                return call;
            } catch (error) {
                if (pending === local) {
                    pending = undefined;
                    release(local);
                }
                throw error;
            }
        },
        async accept(call, video) {
            const p = need();
            const local = await acquire(video);
            made(call, local, await listed(local, video));
            try {
                await p.call("call_accept", { call, video });
            } catch (error) {
                end(call);
                throw error;
            }
        },
        decline: async (call) => void (await need().call("call_decline", { call })),
        async hangup(call) {
            try {
                await need().call("call_hangup", { call });
            } finally {
                end(call);
            }
        },
        setMuted(call, muted) {
            const live = lives.get(call);
            if (!live) return;
            live.muted = muted;
            live.legs.forEach((leg) => send(live, leg));
            say(live);
            told();
        },
        async setCamera(call, on) {
            const live = lives.get(call);
            if (!live || on === live.camera) return;
            setVideo(live, on ? await camera() : null);
            if (on) void look(live);
        },
        async switchCamera(call) {
            const live = lives.get(call);
            const now = live?.local.getVideoTracks()[0];
            if (!live || !now) return;
            const all = ((await deps.devices?.enumerateDevices()) ?? []).filter((device) => device.kind === "videoinput" && device.deviceId);
            if (all.length < 2) return;
            const at = all.findIndex((device) => device.deviceId === now.getSettings().deviceId);
            setVideo(live, await camera(all[(at + 1) % all.length].deviceId));
        },
        setOutput(call, id) {
            const live = lives.get(call);
            if (!live || !live.outputs.some((output) => output.id === id)) return;
            live.output = id;
            told();
        },
        media(call) {
            const live = lives.get(call);
            if (!live) return NO_MEDIA;
            const verified = [...live.legs.values()].filter((leg) => leg.verified && !leg.over);
            const route: CallRoute = verified.some((leg) => leg.route === "relayed") ? "relayed" : verified.some((leg) => leg.route === "direct") ? "direct" : null;
            return {
                muted: live.muted,
                camera: live.camera,
                route,
                relayFrom: route === "relayed" ? (verified.find((leg) => leg.relayFrom)?.relayFrom ?? null) : null,
                relay: live.relay,
                allowanceUsed: live.allowanceUsed,
                cameras: live.cameras,
                outputs: live.outputs,
                output: live.output,
                self: live.local,
                // ONLY what the plugin said is verified is ever handed to the screen.
                remote: verified.map((leg) => ({ leg: leg.leg, account: leg.account, stream: leg.remote })),
            };
        },
        subscribe(listener) {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
    };
};
