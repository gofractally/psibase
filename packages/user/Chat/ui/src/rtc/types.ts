// THE PAGE'S SIDE OF THE CARRIERS (../../../DESIGN.md: "Transport",
// "Introductions", "Calls", and the API's "Carriers" and "Calls" lines).
//
// The plugin decides everything: who is introduced to whom, what goes over
// which channel, whether a peer or a call is verified. The page owns only
// what only a browser has: RTCPeerConnection and its data channels, the
// media (camera, microphone, the elements that play), and the dock's
// channel to the provider's introducer. THIS FILE IS THAT SEAM:
//
//   - `RtcEvents` / `RtcMethods`: the plugin's events the rtc module hears
//     and the methods it calls, with the shapes of DESIGN.md;
//   - `Rtc`: what the page's components have of the module. They call no
//     `rtc_*`, `intro_*` or `call_sdp` themselves and make no
//     RTCPeerConnection: they press these callbacks and draw `CallMedia`.
//
// ONE implementation is wired, at one place (`main.tsx`). `./none.ts` is
// the one that has no carrier: calls are asked of the plugin and answered
// by it, no connection and no media are made. The real one replaces it
// there and touches no component.
import type { Hex } from "@/plugin";

// ------------------------------------------------ what the plugin tells the page

export type RtcEvents = {
    /** Make an offer to that device (non-trickle: gather ICE, at most 2 s, then `rtc_local`). */
    rtc_offer: { cid: string; account: string; device: Hex };
    /** Take this offer and make an answer (`rtc_local`). */
    rtc_answer: { cid: string; account: string; device: Hex; sdp: string };
    /** Take this answer. */
    rtc_accept: { cid: string; sdp: string };
    /** Send these bytes (hex) over the connection's data channel: one frame, at most 16 KiB. */
    rtc_send: { cid: string; bytes: Hex };
    rtc_close: { cid: string };
    /** Pass these sealed bytes (hex) to those accounts through the introducer of `provider` (the dock's channel). */
    intro_send: { to: string[]; provider: string; bytes: Hex };
    /** A call's renegotiation, to apply to the connection `cid`: `kind` is "offer" or "answer". */
    call_sdp: { call: Hex; cid: string; kind: "offer" | "answer"; sdp: string };
};

// ------------------------------------------------ what the page tells the plugin

type In<A extends object, R = null> = { args: A; result: R };

export type RtcMethods = {
    /** The offer or answer this page made for `cid`, ICE gathered. */
    rtc_local: In<{ cid: string; sdp: string }>;
    /** The data channel is open; the two DTLS fingerprints (SHA-256, hex of 32 bytes) of the SDP actually applied. */
    rtc_open: In<{ cid: string; fp_local: Hex; fp_remote: Hex }>;
    /** One frame that came over the channel (hex). */
    rtc_frame: In<{ cid: string; bytes: Hex }>;
    rtc_closed: In<{ cid: string }>;
    rtc_failed: In<{ cid: string }>;
    /** Whether the introducer can be reached now (in the dock, with somebody signed in). */
    intro_state: In<{ up: boolean }>;
    /** Sealed bytes the introducer delivered (hex). */
    intro_frame: In<{ bytes: Hex }>;
    presence: In<{ accounts: { account: string; online: boolean }[] }>;
    /** The offer or answer this page made for a call's media on `cid`, with the fingerprints of the SDP in use. */
    call_sdp: In<{ call: Hex; cid: string; kind: "offer" | "answer"; sdp: string; fp_local: Hex; fp_remote: Hex }>;
};

/** The four calls about a call that the module makes for the components (the press is its gesture for the media). */
export type CallMethods = {
    call_start: In<{ conv: Hex; video: boolean }, Hex>;
    call_accept: In<{ call: Hex }>;
    call_decline: In<{ call: Hex }>;
    call_hangup: In<{ call: Hex }>;
};

type Calls = RtcMethods & CallMethods;

/** The plugin, as the rtc module needs it: these events and methods and no others. */
export interface RtcPlugin {
    call<K extends keyof Calls>(method: K, args: Calls[K]["args"]): Promise<Calls[K]["result"]>;
    on<K extends keyof RtcEvents>(event: K, handler: (args: RtcEvents[K]) => void): () => void;
}

/**
 * `ice_servers()` of DESIGN.md is the rtc module's own (a page function, not a plugin method): empty lists today
 * (host candidates only); the node's endpoint later, behind the one constant `ICE_FROM_NODE`.
 */
export type IceServers = { stun: string[]; turn: { urls: string[]; username: string; credential: string; expires: number }[] };

// ------------------------------------------------ what the components have

/** How a call's media travels, from the connection's own statistics; null: not known (yet), and nothing is said. */
export type CallRoute = "direct" | "relayed" | null;

/** What the page draws of a call's media. The call's STATE and whether it is VERIFIED are the plugin's `call` event, never this. */
export type CallMedia = {
    muted: boolean;
    /** This device's camera is being sent. */
    camera: boolean;
    route: CallRoute;
};

export interface Rtc {
    /**
     * Begins: hears the plugin's `rtc_*`, `intro_send` and `call_sdp` events and reports back, for as long as the
     * page is shown as `user`. Returns how to stop (the session ended, the page goes).
     */
    start(plugin: RtcPlugin, user: string): () => void;

    /** The person pressed a call button: the media is asked for (the press is the gesture) and the plugin is told `call_start`. Resolves with the call. */
    startCall(conv: Hex, video: boolean): Promise<Hex>;
    /** Accept: the media is asked for, then `call_accept`. */
    accept(call: Hex): Promise<void>;
    /** Decline a call that rings here: `call_decline`. */
    decline(call: Hex): Promise<void>;
    /** Hang up, or stop ringing: `call_hangup`; this device's media stops. */
    hangup(call: Hex): Promise<void>;
    setMuted(call: Hex, muted: boolean): void;
    setCamera(call: Hex, on: boolean): void;

    /** The media of a call as it is now. */
    media(call: Hex): CallMedia;
    /** Told when `media(call)` of any call changed. Returns how to stop. */
    subscribe(listener: () => void): () => void;
    /**
     * WHERE A CALL'S PICTURES AND SOUND GO: the call bar hands over an empty element of its own for the call
     * while it is shown, and the module puts its `<video>` / `<audio>` elements in it (and takes them out again).
     * Returns how to give the element back.
     */
    attach(call: Hex, into: HTMLElement): () => void;
}
