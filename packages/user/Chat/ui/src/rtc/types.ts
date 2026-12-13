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
//     `rtc_*`, `intro_state`, `presence` or `call_local` themselves and make
//     no RTCPeerConnection: they press these callbacks and draw
//     `CallMedia` and `route`.
//
// ONE implementation is wired, at one place (`main.tsx`): `./live.ts`, the
// data channels, with `./media.ts`, a call's media. `./none.ts` is the one
// that has no carrier (a browser with no RTCPeerConnection): no connection
// is made, and a call button says that this browser cannot make calls.
//
// THE INTRODUCTIONS themselves (a sealed hello, offer or answer) are
// envelopes of Chat's message schema that the plugin packs and opens, and
// they travel as everything else does through the dock's introducer: the
// plugin's `peer_send` and `peer_in` (../peer.ts). This module never sees
// one.
import type { Connection, ConvLine, Hex, Ms, Page } from "@/plugin";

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
    /** A call on this device changed: this is how it is now. */
    call: { info: CallLine };
    /** Make a connection for the call's media to `account`, and its offer (non-trickle; then `call_local`). */
    call_offer: { call: Hex; leg: string; account: string };
    /** Take this offer, make the connection and its answer (`call_local`). */
    call_answer: { call: Hex; leg: string; account: string; sdp: string };
    /** Take this answer. */
    call_accept: { call: Hex; leg: string; sdp: string };
    /** Close that connection. */
    call_close: { call: Hex; leg: string };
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
    /**
     * Whether the introducer can be reached now (in the dock, with somebody signed in). Said at every start of the
     * page: the plugin outlives a page, and the connections of the page before went with it.
     */
    intro_state: In<{ up: boolean }>;
    /** Who is here for Chat, as `dock.peer.isPresent` said: at most 64 at a time. */
    presence: In<{ accounts: { account: string; online: boolean }[] }>;
    /** The offer or the answer this page made for the connection `leg` of a call (ICE gathered). */
    call_local: In<{ call: Hex; leg: string; sdp: string }>;
    /**
     * The connection `leg` stands: the two DTLS fingerprints (SHA-256, hex of 32 bytes) of the descriptions it
     * uses. The plugin compares them with what the two accounts signed; the `call` event that follows says
     * `verified` for it, or `call_close` comes. NOTHING IS SENT OR PLAYED BEFORE THAT.
     */
    call_connected: In<{ call: Hex; leg: string; fp_local: Hex; fp_remote: Hex }>;
    /** The connection `leg` could not be made, or ended. */
    call_lost: In<{ call: Hex; leg: string }>;
    /** What this device sends now. */
    call_media: In<{ call: Hex; audio: boolean; video: boolean }>;
    /** The call on this device, if any (and the one that ended last). */
    calls: In<Record<string, never>, CallLine[]>;
};

/** The calls about a call that the module makes for the components (the press is its gesture for the media). */
export type CallMethods = {
    call_start: In<{ conv: Hex; video: boolean }, Hex>;
    call_accept: In<{ call: Hex; video: boolean }>;
    call_decline: In<{ call: Hex }>;
    call_hangup: In<{ call: Hex }>;
};

export type CallState = "ringing-out" | "ringing-in" | "connecting" | "active" | "ended";
/** A connection of a call, to one account (the plugin's api, `CallPeer`). */
export type CallPeer = {
    account: string;
    device: Hex | "";
    leg: string;
    state: "ringing" | "connecting" | "active";
    /** The connection to it is the one both accounts signed: the only thing "verified" is ever said from. */
    verified: boolean;
    /** What it says it sends. */
    audio: boolean;
    video: boolean;
};
/** A call on this device (the plugin's api, `CallInfo`). */
export type CallLine = {
    call: Hex;
    conv: Hex;
    group: boolean;
    /** Who called. */
    from: string;
    outgoing: boolean;
    video: boolean;
    state: CallState;
    /**
     * Of a call that ended: "" (hung up), "declined", "busy", "no-answer", "missed", "cancelled",
     * "answered-elsewhere", "declined-elsewhere", "unverified", "failed", "over", "unreachable".
     */
    reason: string;
    /** Every connection of the call is verified (and there is one). */
    verified: boolean;
    at_ms: Ms;
    /** When its first connection was verified; 0: not yet. */
    active_ms: Ms;
    /** What this device sends. */
    audio: boolean;
    camera: boolean;
    peers: CallPeer[];
};

/**
 * WHY THE MICROPHONE OR THE CAMERA COULD NOT BE HAD, typed: the screen says which and how to allow it, and the call
 * is not started.
 *   "blocked":     the frame Chat is shown in may not use them (the account turned it off in Home's Settings);
 *   "denied":      the person, or the browser's setting for this site, said no;
 *   "none":        this device has no microphone (or, for `video`, no camera);
 *   "in-use":      the device could not be read (another app has it);
 *   "unsupported": this browser has no way to make a call here;
 *   "no-relay":    (not of the media) "relay only" is on in Settings and there is no relay server: the call could
 *                  not connect, so it is not attempted.
 */
export type MediaRefusal = "blocked" | "denied" | "none" | "in-use" | "unsupported" | "no-relay";
export class MediaRefused extends Error {
    constructor(
        readonly kind: MediaRefusal,
        /** The camera was asked for too. */
        readonly video: boolean,
    ) {
        super(`media ${kind}`);
        this.name = "MediaRefused";
    }
}

/** The one read the module makes: whose presence to ask (the accounts at the top of the list). */
export type ListMethods = {
    conversations: In<{ page: Page }, Connection<ConvLine>>;
};

/** What the module hears: its own events, and that the plugin's status changed (Chat was opened, or closed). */
type Heard = RtcEvents & { status: Record<string, never> };

type Calls = RtcMethods & CallMethods & ListMethods;

/** The plugin, as the rtc module needs it: these events and methods and no others. */
export interface RtcPlugin {
    call<K extends keyof Calls>(method: K, args: Calls[K]["args"]): Promise<Calls[K]["result"]>;
    on<K extends keyof Heard>(event: K, handler: (args: Heard[K]) => void): () => void;
}

/**
 * The STUN and TURN servers a connection may try: `dock.peer.iceServers()`, and nothing else. The dock merges what
 * the account's host offers and the servers the person added in Settings, in the person's order. Empty lists
 * today (host candidates only). A dock that does not say `from`, `relayOnly` or `hostFailure` means "host",
 * false and null.
 */
export type IceServers = {
    stun: string[];
    /**
     * `expires`: seconds since 1970 until when the credential holds; 0: it does not expire. `refreshAt`: seconds
     * since 1970 when to ask again and hand the new entry to the connection; 0 or absent: never. `from`: whose
     * server it is. A host's entry is ONE entry whose `urls` holds its STUN and TURN addresses together.
     */
    turn: { urls: string | string[]; username: string; credential: string; expires: number; refreshAt?: number; from?: "host" | "own" }[];
    /** The person's choice "never show my address": connections are made through a relay or not at all. */
    relayOnly?: boolean;
    /** Why the account's host gave nothing (the person's own servers still hold); null: it answered. */
    hostFailure?: "no-host" | "no-allowance" | "host-unreachable" | null;
};

// ------------------------------------------------ what the components have

/** How a connection's bytes travel, from the connection's own statistics; null: not known (yet), and nothing is said. */
export type CallRoute = "direct" | "relayed" | null;

/** What the page draws of a call's media. The call's STATE and whether it is VERIFIED are the plugin's `call` event, never this. */
export type CallMedia = {
    muted: boolean;
    /** This device's camera is being sent. */
    camera: boolean;
    route: CallRoute;
    /** Whose relay carries it, where `route` is "relayed" and that can be told: the account's host's, or a server the person added. */
    relayFrom: "host" | "own" | null;
    /**
     * Why the call has NO RELAY AT ALL (./ice.ts): the account's host gave none and the person added none. It goes
     * on with the devices' own addresses only, and the screen says so. null: nothing failed (a host that simply
     * offers none included), or there is a relay.
     */
    relay: "no-host" | "no-allowance" | "host-unreachable" | null;
    /** The account's host gives it no more relay this month ("no-allowance"): said on the screen, whatever else carries the call. */
    allowanceUsed: boolean;
    /** How many cameras this device has: "switch camera" is offered only above one. */
    cameras: number;
    /**
     * Where the sound can be played (speaker, earpiece, a headset), where the browser lets a page choose
     * (`setSinkId`); empty where it does not: then the device's own controls decide, and no button is shown.
     */
    outputs: { id: string; label: string }[];
    /** The chosen one ("": the browser's default). */
    output: string;
    /** This device's own picture and sound (never played back as sound), while there is one. */
    self: MediaStream | null;
    /** What arrives, by connection: ONLY of connections the plugin said are verified. */
    remote: { leg: string; account: string; stream: MediaStream }[];
};

export interface Rtc {
    /**
     * Begins: hears the plugin's `rtc_*` and `call_*` events and reports back, for as long as the
     * page is shown as `user`. Returns how to stop (the session ended, the page goes).
     */
    start(plugin: RtcPlugin, user: string): () => void;

    /**
     * The person pressed a call button: the microphone (and the camera) is asked for FIRST (the press is the
     * gesture), and only with it is the plugin told `call_start`. Rejects with `MediaRefused` where it cannot be
     * had: no call was started. Resolves with the call.
     */
    startCall(conv: Hex, video: boolean): Promise<Hex>;
    /** Accept: the media is asked for, then `call_accept`. Rejects with `MediaRefused`: the call still rings. */
    accept(call: Hex, video: boolean): Promise<void>;
    /** Decline a call that rings here: `call_decline`. */
    decline(call: Hex): Promise<void>;
    /** Hang up, or stop ringing: `call_hangup`; this device's media stops. */
    hangup(call: Hex): Promise<void>;
    /** Mute: nothing of the microphone is sent (the track is taken off every connection). */
    setMuted(call: Hex, muted: boolean): void;
    /** Camera on (asked for if it was not: `MediaRefused`) or off (nothing of it is sent, and it is released). */
    setCamera(call: Hex, on: boolean): Promise<void>;
    /** The next camera of the device (front, back). */
    switchCamera(call: Hex): Promise<void>;
    /** Where the sound is played: one of `media(call).outputs`. */
    setOutput(call: Hex, id: string): void;

    /** The media of a call as it is now. */
    media(call: Hex): CallMedia;
    /**
     * How the data channel to `account` travels: "relayed" where a TURN server carries it (the bytes are sealed
     * all the same), "direct" where the two devices reach each other; null: there is none, or it is not known.
     * WHETHER THERE IS A VERIFIED CHANNEL is the plugin's word (`ConvInfo.direct`), never this.
     */
    route(account: string): CallRoute;
    /** Told when `media(call)` of any call or `route(account)` of any account changed. Returns how to stop. */
    subscribe(listener: () => void): () => void;
}
