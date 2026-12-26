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
// dock's word (`dock.peer.iceServers()`) and nobody else's, ASKED AS EACH
// CONNECTION IS MADE: what the relay of the person's own host gave (its
// credential ends within the hour, and the dock hands out the one it
// holds) and what the person configured themselves. The dock gives none
// today (common-lib dock.ts says what of it is built), so the candidates are
// this machine's own addresses.
//
// WHO IS HERE: for the accounts at the top of the list of conversations the
// dock is asked now and then (`isPresent`, which only a contact's dock
// answers), while the page is shown; the plugin is told (`presence`) and
// says hello to those that are.
//
// CALLS are not built: the buttons go to the plugin (./none.ts, `callsOnly`).
import { type Hex, first, fromHex, toHex } from "@/plugin";

import { callsOnly } from "./none";
import type { CallRoute, IceServers, Rtc, RtcPlugin } from "./types";

/** The data channel's label. */
export const LABEL = "chat";
/** How long the candidates are gathered for before the description is sent as it is. */
export const GATHER_MS = 2000;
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
};

/**
 * THE DTLS FINGERPRINT OF A DESCRIPTION: the SHA-256 one, as hex of 32 bytes. null where there is none, where one
 * is not SHA-256's size, or where the description names two DIFFERENT ones (which of them the connection uses is
 * then not known here, and nothing is said rather than something wrong).
 */
/** The most bytes of a description the plugin takes (`chat_core::wire::MAX_SDP`). */
export const MAX_SDP = 12_000;

/**
 * A DESCRIPTION THAT FITS. One of up to `MAX_SDP` bytes goes as it is (the plugin sends an introduction larger
 * than the introducer passes at once in parts: nothing is cut for that). A machine with very many addresses can
 * gather more candidates than that: then candidates are left out, one at a time, each time the LAST one of the
 * kind (host, srflx, prflx, relay) there are most of, until it fits. So every kind that was gathered stays, the
 * first of each longest, and what is left out is one of many alike. Nothing else of the description is touched.
 */
export const fitted = (sdp: string): string => {
    const size = (text: string) => new TextEncoder().encode(text).length;
    let over = size(sdp) - MAX_SDP;
    if (over <= 0) return sdp;
    const lines = sdp.split("\r\n");
    const kindOf = (line: string) => (line.startsWith("a=candidate:") ? (/ typ (\S+)/.exec(line)?.[1] ?? "?") : null);
    const byKind = new Map<string, number[]>();
    lines.forEach((line, at) => {
        const kind = kindOf(line);
        if (kind !== null) byKind.set(kind, [...(byKind.get(kind) ?? []), at]);
    });
    const out = new Set<number>();
    while (over > 0) {
        const most = [...byKind.values()].reduce<number[]>((most, of) => (of.length > most.length ? of : most), []);
        const at = most.pop();
        if (at === undefined) break;
        out.add(at);
        over -= size(lines[at]) + 2;
    }
    return lines.filter((_, at) => !out.has(at)).join("\r\n");
};

export const fingerprintOf = (sdp: string | undefined | null): Hex | null => {
    let found: string | null = null;
    for (const line of (sdp ?? "").split(/\r?\n/)) {
        const said = /^a=fingerprint:\s*(\S+)\s+(\S+)\s*$/i.exec(line);
        if (!said || said[1].toLowerCase() !== "sha-256") continue;
        if (!/^[0-9a-f]{2}(:[0-9a-f]{2}){31}$/i.test(said[2])) return null;
        const hex = said[2].replace(/:/g, "").toLowerCase();
        if (found !== null && found !== hex) return null;
        found = hex;
    }
    return found;
};

/** A description with its candidates: when gathering is complete, or after `ms` with what there is. */
export const gathered = (pc: RTCPeerConnection, ms = GATHER_MS): Promise<void> =>
    new Promise((resolve) => {
        if (pc.iceGatheringState === "complete") return resolve();
        const done = () => {
            clearTimeout(timer);
            pc.removeEventListener("icegatheringstatechange", changed);
            pc.removeEventListener("icecandidate", candidate);
            resolve();
        };
        const changed = () => pc.iceGatheringState === "complete" && done();
        // (The candidate that is null is the last.)
        const candidate = (event: Event) => (event as RTCPeerConnectionIceEvent).candidate === null && done();
        const timer = setTimeout(done, ms);
        pc.addEventListener("icegatheringstatechange", changed);
        pc.addEventListener("icecandidate", candidate);
    });

/** The dock's servers as a connection takes them. */
export const configOf = (ice: IceServers): RTCConfiguration => ({
    iceServers: [...ice.stun.map((urls) => ({ urls })), ...ice.turn.map((turn) => ({ urls: turn.urls, username: turn.username, credential: turn.credential }))],
});

/** How the connection's bytes travel: by the candidate pair in use. */
export const routeOf = async (pc: RTCPeerConnection): Promise<CallRoute> => {
    try {
        const stats = await pc.getStats();
        const all: Record<string, unknown>[] = [];
        stats.forEach((one: Record<string, unknown>) => all.push(one));
        const transport = all.find((s) => s.type === "transport" && typeof s.selectedCandidatePairId === "string");
        const pair = all.find((s) => s.type === "candidate-pair" && (transport ? s.id === transport.selectedCandidatePairId : s.nominated === true && s.state === "succeeded"));
        if (!pair) return null;
        const kind = (id: unknown) => all.find((s) => s.id === id)?.candidateType;
        const local = kind(pair.localCandidateId);
        const remote = kind(pair.remoteCandidateId);
        if (typeof local !== "string" || typeof remote !== "string") return null;
        return local === "relay" || remote === "relay" ? "relayed" : "direct";
    } catch {
        return null;
    }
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
    const calls = callsOnly();
    const make = deps.make ?? ((config: RTCConfiguration) => new RTCPeerConnection(config));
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

    const begin = async (plugin: RtcPlugin, ice: Promise<RTCConfiguration>, cid: string, account: string, offer: string | null) => {
        const old = conns.get(cid);
        if (old) end(plugin, old, false);
        let pc: RTCPeerConnection;
        try {
            pc = make(await ice);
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
            calls.bind(plugin);
            let over = false;
            const quiet = () => undefined;
            // THE INTRODUCER, and the servers: both the dock's word. Outside the dock there is neither.
            const up = deps.peer.present().then(
                () => true,
                () => false,
            );
            // (Asked for each connection, when it is made: none is asked for before, and none is kept here. Where the
            // dock gives none, or does not answer: none, and a direct connection is tried.)
            const ice = () => up.then((is) => (is ? deps.peer.iceServers() : { stun: [], turn: [] })).then(configOf, () => configOf({ stun: [], turn: [] }));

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
                plugin.on("rtc_offer", ({ cid, account }) => void begin(plugin, ice(), cid, account, null)),
                plugin.on("rtc_answer", ({ cid, account, sdp }) => void begin(plugin, ice(), cid, account, sdp)),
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
                // (The chat key was opened or published: those that are here can be said hello to now.)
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
                calls.bind(undefined);
            };
        },
    };
};
