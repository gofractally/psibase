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
//     `rtc_*`, `intro_state`, `presence` or `call_sdp` themselves and make
//     no RTCPeerConnection: they press these callbacks and draw
//     `CallMedia` and `route`.
//
// ONE implementation is wired, at one place (`main.tsx`): `./live.ts`, the
// data channels. `./none.ts` is the one that has no carrier (a browser
// with no RTCPeerConnection): no connection is made. A CALL'S MEDIA is not
// built in either: the call buttons are passed to the plugin (`./none.ts`,
// `callsOnly`).
//
// THE INTRODUCTIONS themselves (a sealed hello, offer or answer) are
// envelopes of Chat's message schema that the plugin packs and opens, and
// they travel as everything else does through the dock's introducer: the
// plugin's `peer_send` and `peer_in` (../peer.ts). This module never sees
// one.
import type { Connection, ConvLine, Hex, Page } from "@/plugin";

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
    /**
     * Whether the introducer can be reached now (in the dock, with somebody signed in). Said at every start of the
     * page: the plugin outlives a page, and the connections of the page before went with it.
     */
    intro_state: In<{ up: boolean }>;
    /** Who is here for Chat, as `dock.peer.isPresent` said: at most 64 at a time. */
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

/** The one read the module makes: whose presence to ask (the accounts at the top of the list). */
export type ListMethods = {
    conversations: In<{ page: Page }, Connection<ConvLine>>;
};

/** What the module hears: its own events, and that the plugin's status changed (the chat key was opened or published). */
type Heard = RtcEvents & { status: Record<string, never> };

type Calls = RtcMethods & CallMethods & ListMethods;

/** The plugin, as the rtc module needs it: these events and methods and no others. */
export interface RtcPlugin {
    call<K extends keyof Calls>(method: K, args: Calls[K]["args"]): Promise<Calls[K]["result"]>;
    on<K extends keyof Heard>(event: K, handler: (args: Heard[K]) => void): () => void;
}

/** The STUN and TURN servers a connection may try: `dock.peer.iceServers()`, and nothing else. Empty lists today (host candidates only). */
export type IceServers = { stun: string[]; turn: { urls: string | string[]; username: string; credential: string; expires: number }[] };

// ------------------------------------------------ what the components have

/** How a connection's bytes travel, from the connection's own statistics; null: not known (yet), and nothing is said. */
export type CallRoute = "direct" | "relayed" | null;

/**
 * WHETHER THIS DEVICE'S MICROPHONE, CAMERA AND SCREEN CAN BE USED BY THIS PAGE, as the module finds it without
 * asking the person anything:
 *   "ok"           nothing is known against it;
 *   "not-allowed"  the account does not let Chat have it (Home's setting "May use the camera and microphone": the
 *                  frame was not given it, so asking the browser would fail);
 *   "refused"      the browser, or the person in the browser's own question, refused it;
 *   "unsupported"  this browser has no such thing (a phone's browser cannot share a screen).
 * A control that would fail is drawn disabled, with this as its reason.
 */
export type Access = "ok" | "not-allowed" | "refused" | "unsupported";
export type Devices = { microphone: Access; camera: Access; screen: Access };

/** How the connection to one person of a call stands, from the connection's own state. */
export type Link = "connecting" | "on" | "lost";

/** What one OTHER person of a call sends, as this device has it: whether their sound, camera and screen arrive, and whether they speak now. */
export type PersonMedia = { muted: boolean; camera: boolean; screen: boolean; speaking: boolean; link: Link };

/** What the page draws of a call's media. The call's STATE and whether it is VERIFIED are the plugin's `call` event, never this. */
export type CallMedia = {
    muted: boolean;
    /** This device's camera is being sent. */
    camera: boolean;
    route: CallRoute;
    /** This device's screen is being sent. */
    screen: boolean;
    /** This device's microphone hears the person speak now. */
    speaking: boolean;
    /** This device has no network now: nobody of the call is reached until it is back. */
    offline: boolean;
    /** The others of the call, by account as the plugin's `call` event names them; one that is not here has sent nothing yet. */
    people: Record<string, PersonMedia>;
};

/** Whose picture an element is for: a person's camera, or the screen they share. */
export type Stream = { account: string; what: "camera" | "screen" };

export interface Rtc {
    /**
     * Begins: hears the plugin's `rtc_*` and `call_sdp` events and reports back, for as long as the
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
    /** Share this device's screen, or stop. */
    setScreen(call: Hex, on: boolean): void;
    /** Whether this device's microphone, camera and screen can be used here, as it is known now (nothing is asked for it). */
    access(): Devices;

    /** The media of a call as it is now. */
    media(call: Hex): CallMedia;
    /**
     * How the data channel to `account` travels: "relayed" where a TURN server carries it (the bytes are sealed
     * all the same), "direct" where the two devices reach each other; null: there is none, or it is not known.
     * WHETHER THERE IS A VERIFIED CHANNEL is the plugin's word (`ConvInfo.direct`), never this.
     */
    route(account: string): CallRoute;
    /** Told when `media(call)` of any call, `route(account)` of any account or `access()` changed. Returns how to stop. */
    subscribe(listener: () => void): () => void;
    /**
     * WHERE A CALL'S PICTURES AND SOUND GO: the page hands over an empty element of its own for as long as it is
     * shown, and the module puts its `<video>` / `<audio>` elements in it (and takes them out again). With `of`:
     * that person's camera, or the screen they share, and nothing else (a tile of the page's own layout; the
     * person's own account: what this device sends). Without: the call's sound.
     * Returns how to give the element back.
     */
    attach(call: Hex, into: HTMLElement, of?: Stream): () => void;
}
