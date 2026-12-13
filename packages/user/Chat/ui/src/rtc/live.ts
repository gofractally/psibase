// THE RTC MODULE THAT MAKES DATA CHANNELS (./types.ts; ../../../DESIGN.md,
// "Transport"). It does what only a browser can and decides nothing:
//
//   - the plugin says `rtc_offer` / `rtc_answer` / `rtc_accept` and this
//     makes the RTCPeerConnection, ONE ordered reliable data channel
//     ("chat"), and the offer or the answer WITH ITS CANDIDATES IN IT
//     (non-trickle: gathering is waited for, at most `GATHER_MS`), which the
//     plugin seals and sends (`rtc_local`);
//   - when the channel opens, the plugin is told the two DTLS fingerprints
//     (SHA-256) OF THE DESCRIPTIONS THAT WERE APPLIED (`rtc_open`). The
//     plugin signs them in its hello and checks the other side's: a
//     connection somebody stands in the middle of has other fingerprints at
//     its two ends, and is refused there. Nothing here is trusted for that;
//   - frames go both ways as bytes (`rtc_send`, `rtc_frame`), in order, and
//     no more is handed to the channel than it has room for;
//   - whatever ends a connection is said once (`rtc_closed`; `rtc_failed`
//     for one that never opened), and the plugin sends by the mailbox what
//     was on its way.
//
// THE INTRODUCER: at every start the plugin is told whether the dock's
// introducer is there (`intro_state`): in the dock, with somebody signed
// in. Outside the dock it is not, and the plugin's one fallback (the
// chain's signal) carries the offers and answers. The ICE servers are the
// dock's word (`dock.peer.iceServers()`) and nobody else's: empty today, so
// the candidates are this machine's own addresses.
//
// WHO IS HERE: for the accounts at the top of the list of conversations the
// dock is asked now and then (`isPresent`, which only a contact's dock
// answers), while the page is shown; the plugin is told (`presence`) and
// says hello to those that are.
//
// A CALL'S MEDIA is ./media.ts: a connection of its own for each pair of a call, made with the same servers.
import { first, fromHex, toHex } from "@/plugin";

import { type IceSource, iceFor } from "./ice";
import { type MediaDeps, mediaCalls } from "./media";
import { fingerprintOf, fitted, gathered, routeOf } from "./sdp";
import type { CallRoute, IceServers, Rtc, RtcPlugin } from "./types";

export { GATHER_MS, MAX_SDP, configOf, fingerprintOf, fitted, gathered, routeOf } from "./sdp";

/** The data channel's label. */
export const LABEL = "chat";
/** How long a connection may take from its first step to an open channel. */
export const OPEN_MS = 20_000;
/** The most bytes of one frame (chat-core `MAX_FRAME`): a larger one ends the connection. */
export const MAX_FRAME = 16 * 1024;
/** Above this many bytes waiting in the channel nothing more is handed to it, until it is below `LOW_WATER`. */
export const HIGH_WATER = 1024 * 1024;
export const LOW_WATER = 256 * 1024;
/** The most frames kept for a channel that has no room: more ends the connection (the plugin sends by the mailbox). */
export const MAX_QUEUED = 4096;
/** How often the dock is asked who is here, and of how many accounts. */
export const PRESENCE_MS = 30_000;
export const PRESENCE_ACCOUNTS = 12;
/** A change of the plugin's status asks again, but not more often than this. */
export const PRESENCE_AGAIN_MS = 5000;

/** As much of `dock.peer` as is used. */
export interface LivePeer {
    present(): Promise<void>;
    isPresent(account: string): Promise<boolean>;
    iceServers(): Promise<IceServers>;
}

export type LiveDeps = {
    peer: LivePeer;
    make?: (config: RTCConfiguration) => RTCPeerConnection;
    /** `dock.every`: periodic work that stops while the page is not shown. */
    every?: (ms: number, work: () => unknown) => () => void;
    /** Hears that the page goes (`pagehide`). Returns how to stop hearing. */
    onLeave?: (leave: () => void) => () => void;
    now?: () => number;
    /** What a call's media needs of the browser (./media.ts); the browser's own where not given. */
    media?: Partial<MediaDeps>;
};

type Conn = {
    cid: string;
    account: string;
    pc: RTCPeerConnection;
    channel?: RTCDataChannel;
    /** The channel opened and the plugin was told. */
    open: boolean;
    over: boolean;
    /** What the plugin is told of this connection, one after the other: it hears `rtc_open` before any frame. */
    told: Promise<unknown>;
    /** Frames the channel had no room for. */
    queue: Uint8Array<ArrayBuffer>[];
    timer: ReturnType<typeof setTimeout>;
    route: CallRoute;
};

export const liveRtc = (deps: LiveDeps): Rtc => {
    const make = deps.make ?? ((config: RTCConfiguration) => new RTCPeerConnection(config));
    const calls = mediaCalls({ make, ...deps.media });
    const every = deps.every ?? ((ms: number, work: () => unknown) => ((timer) => () => clearInterval(timer))(setInterval(work, ms)));
    const onLeave =
        deps.onLeave ??
        ((leave: () => void) => {
            window.addEventListener("pagehide", leave);
            return () => window.removeEventListener("pagehide", leave);
        });
    const now = deps.now ?? (() => Date.now());
    const conns = new Map<string, Conn>();

    /** Ends a connection: once. `tell`: the plugin does not know yet. */
    const end = (plugin: RtcPlugin, conn: Conn, tell: boolean) => {
        if (conn.over) return;
        conn.over = true;
        clearTimeout(conn.timer);
        if (conns.get(conn.cid) === conn) conns.delete(conn.cid);
        conn.queue = [];
        try {
            // (The channel first: its closing is told to the other side, which then need not wait to find out.)
            conn.channel?.close();
            conn.pc.close();
        } catch {
            // It is over either way.
        }
        if (tell) void conn.told.then(() => plugin.call(conn.open ? "rtc_closed" : "rtc_failed", { cid: conn.cid })).catch(() => undefined);
        if (conn.route) calls.told();
    };

    const say = (conn: Conn, what: () => Promise<unknown>) => {
        conn.told = conn.told.then(() => (conn.over ? undefined : what())).catch(() => undefined);
        return conn.told;
    };

    /** Hands the channel what waits, as far as it has room. */
    const drain = (plugin: RtcPlugin, conn: Conn) => {
        const channel = conn.channel;
        if (!channel || conn.over || channel.readyState !== "open") return;
        while (conn.queue.length && channel.bufferedAmount <= HIGH_WATER) {
            const frame = conn.queue.shift()!;
            try {
                channel.send(frame);
            } catch {
                return end(plugin, conn, true);
            }
        }
    };

    const wire = (plugin: RtcPlugin, conn: Conn, channel: RTCDataChannel) => {
        if (conn.channel || conn.over) return channel.close();
        conn.channel = channel;
        channel.binaryType = "arraybuffer";
        channel.bufferedAmountLowThreshold = LOW_WATER;
        const opened = () => {
            if (conn.open || conn.over) return;
            // (Of the descriptions IN USE: what was applied, never what was meant to be.)
            const mine = fingerprintOf((conn.pc.currentLocalDescription ?? conn.pc.localDescription)?.sdp);
            const theirs = fingerprintOf((conn.pc.currentRemoteDescription ?? conn.pc.remoteDescription)?.sdp);
            if (!mine || !theirs) return end(plugin, conn, true);
            clearTimeout(conn.timer);
            conn.open = true;
            void say(conn, () => plugin.call("rtc_open", { cid: conn.cid, fp_local: mine, fp_remote: theirs }));
            void routeOf(conn.pc).then((route) => {
                if (conn.over || !route) return;
                conn.route = route;
                calls.told();
            });
        };
        channel.addEventListener("open", opened);
        channel.addEventListener("message", (event) => {
            const data: unknown = (event as MessageEvent).data;
            // (Text is no frame of Chat's; a frame above the cap is nobody's who follows the schema.)
            if (!(data instanceof ArrayBuffer)) return;
            if (data.byteLength > MAX_FRAME) return end(plugin, conn, true);
            if (!conn.open) return;
            const bytes = toHex(new Uint8Array(data));
            void say(conn, () => plugin.call("rtc_frame", { cid: conn.cid, bytes }));
        });
        channel.addEventListener("bufferedamountlow", () => drain(plugin, conn));
        channel.addEventListener("close", () => end(plugin, conn, true));
        channel.addEventListener("error", () => end(plugin, conn, true));
        if (channel.readyState === "open") opened();
    };

    const begin = async (plugin: RtcPlugin, ice: IceSource, cid: string, account: string, offer: string | null) => {
        const old = conns.get(cid);
        if (old) end(plugin, old, false);
        let pc: RTCPeerConnection;
        try {
            // (Asked for this connection: ./ice.ts. The host's failure leaves the person's own servers and the devices'
            // own addresses. "Relay only" with no relay: no connection is attempted, and messages go by the mailbox.)
            const list = await iceFor(ice);
            if (list.blocked) throw new Error("relay only, and no relay");
            pc = make(list.config);
        } catch {
            return void plugin.call("rtc_failed", { cid }).catch(() => undefined);
        }
        const conn: Conn = { cid, account, pc, open: false, over: false, told: Promise.resolve(), queue: [], route: null, timer: setTimeout(() => end(plugin, conn, true), OPEN_MS) };
        conns.set(cid, conn);
        pc.addEventListener("connectionstatechange", () => {
            // ("disconnected" too: what is on its way goes by the mailbox at once, and a new connection costs nothing.)
            if (pc.connectionState === "failed" || pc.connectionState === "closed" || pc.connectionState === "disconnected") end(plugin, conn, true);
        });
        try {
            if (offer === null) {
                wire(plugin, conn, pc.createDataChannel(LABEL, { ordered: true }));
                await pc.setLocalDescription(await pc.createOffer());
            } else {
                pc.addEventListener("datachannel", (event) => {
                    const channel = (event as RTCDataChannelEvent).channel;
                    if (channel.label === LABEL) wire(plugin, conn, channel);
                    else channel.close();
                });
                await pc.setRemoteDescription({ type: "offer", sdp: offer });
                await pc.setLocalDescription(await pc.createAnswer());
            }
            await gathered(pc);
            const whole = pc.localDescription?.sdp;
            if (!whole || conn.over) return end(plugin, conn, true);
            const sdp = fitted(whole);
            await say(conn, () => plugin.call("rtc_local", { cid, sdp }));
        } catch {
            end(plugin, conn, true);
        }
    };

    return {
        ...calls,
        route: (account) => {
            let route: CallRoute = null;
            for (const conn of conns.values()) if (conn.account === account && conn.open && conn.route) route = route === "relayed" ? route : conn.route;
            return route;
        },
        start(plugin, user) {
            let over = false;
            const quiet = () => undefined;
            // THE INTRODUCER, and the servers: both the dock's word. Outside the dock there is neither.
            const up = deps.peer.present().then(
                () => true,
                () => false,
            );
            // THE ICE LIST: asked of the dock for every connection and every call (./ice.ts), never kept.
            const ice: IceSource = () => up.then((is) => (is ? deps.peer.iceServers() : { stun: [], turn: [] }));
            // (A call's connections take the same servers, and no others.)
            const unbind = calls.bind(plugin, ice);

            // WHO IS HERE.
            let asked = -Infinity;
            let asking = false;
            const presence = async () => {
                if (over || asking || !(await up)) return;
                asking = true;
                asked = now();
                try {
                    const list = await plugin.call("conversations", { page: first(PRESENCE_ACCOUNTS * 2) });
                    const accounts = [...new Set(list.edges.map((edge) => edge.node).filter((line) => !line.group && !line.request && line.peer && line.peer !== user).map((line) => line.peer!))].slice(0, PRESENCE_ACCOUNTS);
                    if (over) return;
                    // (Told even where nobody is asked about: it is the plugin's turn to say hello again to this account's own devices.)
                    const said = await Promise.all(accounts.map((account) => deps.peer.isPresent(account).then((online) => ({ account, online }), () => ({ account, online: false }))));
                    if (!over) await plugin.call("presence", { accounts: said });
                } catch {
                    // Asked again at the next turn.
                } finally {
                    asking = false;
                }
            };

            const stops = [
                plugin.on("rtc_offer", ({ cid, account }) => void begin(plugin, ice, cid, account, null)),
                plugin.on("rtc_answer", ({ cid, account, sdp }) => void begin(plugin, ice, cid, account, sdp)),
                plugin.on("rtc_accept", ({ cid, sdp }) => {
                    const conn = conns.get(cid);
                    if (conn) conn.pc.setRemoteDescription({ type: "answer", sdp }).catch(() => end(plugin, conn, true));
                }),
                plugin.on("rtc_send", ({ cid, bytes }) => {
                    const conn = conns.get(cid);
                    if (!conn || !conn.open) return;
                    if (conn.queue.length >= MAX_QUEUED) return end(plugin, conn, true);
                    conn.queue.push(new Uint8Array(fromHex(bytes)));
                    drain(plugin, conn);
                }),
                plugin.on("rtc_close", ({ cid }) => {
                    const conn = conns.get(cid);
                    if (conn) end(plugin, conn, false);
                }),
                // (Chat was opened: those that are here can be said hello to now.)
                plugin.on("status", () => now() - asked >= PRESENCE_AGAIN_MS && void presence()),
                onLeave(() => [...conns.values()].forEach((conn) => end(plugin, conn, false))),
            ];
            // The plugin outlives a page: it is told at every start, and forgets the connections of the page before.
            void up
                .then((is) => (over ? undefined : plugin.call("intro_state", { up: is })))
                .catch(quiet)
                .then(() => {
                    if (over) return;
                    void presence();
                    stops.push(every(PRESENCE_MS, presence));
                });
            return () => {
                over = true;
                stops.forEach((stop) => stop());
                [...conns.values()].forEach((conn) => end(plugin, conn, false));
                unbind();
            };
        },
    };
};
