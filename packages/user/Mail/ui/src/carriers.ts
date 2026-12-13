// THE PAGE'S SIDE OF DIRECT DELIVERY (../../DESIGN.md, "Delivery": directly when both are here, else the mailbox).
//
// The plugin decides everything: whom a connection is made with, what goes over it, whether the other side is who
// it says (the two DTLS fingerprints, signed in its hello). The page owns only what only a browser has:
// RTCPeerConnection with its data channel, and the dock's channel to the node's introducer (`dock.peer`). This
// file is that seam and decides nothing.
//
//   - WHAT ARRIVES THROUGH THE INTRODUCER is handed to the plugin (`peer_in`) with who sent it, account and
//     instance: the node's words, never the envelope's. The plugin's `peer_send` is sent; where the dock says the
//     account cannot be reached the plugin is told it is not here (`presence`), and the message goes by the mailbox.
//   - `rtc_offer` / `rtc_answer` / `rtc_accept`: one RTCPeerConnection, ONE ordered reliable data channel
//     ("mail"), and the offer or answer WITH ITS CANDIDATES IN IT (non-trickle: gathering is waited for, at most
//     `GATHER_MS`), which the plugin seals and sends (`rtc_local`).
//   - When the channel opens the plugin is told the two DTLS fingerprints (SHA-256) OF THE DESCRIPTIONS THAT WERE
//     APPLIED (`rtc_open`). Somebody in the middle has other fingerprints at the two ends and is refused there.
//   - Frames go both ways as bytes (`rtc_send`, `rtc_frame`), in order, no more than the channel has room for.
//   - Whatever ends a connection is said once (`rtc_closed`; `rtc_failed` for one that never opened).
//
// NO SERVER OF ANYBODY ELSE'S: the ICE servers are the dock's word (`dock.peer.iceServers()`), empty today, so the
// candidates are this machine's own addresses. Outside the dock there is no introducer and nothing is connected.
//
// This is Chat's rtc/live.ts and peer.ts without the calls, adapted, not imported: the two should be one module of
// common-lib (DESIGN.md, "What should be shared").
import { type Hex, type MailPlugin, fromHex, toHex } from "@/plugin";

export const LABEL = "mail";
/** How long the candidates are gathered for before the description is sent as it is. */
export const GATHER_MS = 2000;
/** How long a connection may take from its first step to an open channel. */
export const OPEN_MS = 20_000;
/** The most bytes of one frame (mail-core `MAX_FRAME` and what the schema adds): a larger one ends the connection. */
export const MAX_FRAME = 16 * 1024 + 128;
export const HIGH_WATER = 1024 * 1024;
export const LOW_WATER = 256 * 1024;
export const MAX_QUEUED = 4096;
/** The most bytes of a description the plugin takes (`mail_core::wire::MAX_SDP`). */
export const MAX_SDP = 12_000;
/** How often the plugin is given its turn to say hello to this account's other devices. */
export const AGAIN_MS = 30_000;

export type IceServers = { stun: string[]; turn: { urls: string | string[]; username: string; credential: string; expires: number }[] };

/** As much of `dock.peer` as is used. */
export interface PeerPort {
    present(): Promise<void>;
    onMessage(handler: (message: { from: string; instance: string; data: Uint8Array }) => void): () => void;
    send(account: string, bytes: Uint8Array, instance?: string): Promise<void>;
    iceServers(): Promise<IceServers>;
}

export type CarrierDeps = {
    peer: PeerPort;
    make?: (config: RTCConfiguration) => RTCPeerConnection;
    /** `dock.every`: periodic work that stops while the page is not shown. */
    every?: (ms: number, work: () => unknown) => () => void;
    onLeave?: (leave: () => void) => () => void;
};

/** A description of at most `MAX_SDP` bytes: candidates are left out, the last of the kind there are most of, until it fits. */
export const fitted = (sdp: string): string => {
    const size = (text: string) => new TextEncoder().encode(text).length;
    let over = size(sdp) - MAX_SDP;
    if (over <= 0) return sdp;
    const lines = sdp.split("\r\n");
    const byKind = new Map<string, number[]>();
    lines.forEach((line, at) => {
        if (!line.startsWith("a=candidate:")) return;
        const kind = / typ (\S+)/.exec(line)?.[1] ?? "?";
        byKind.set(kind, [...(byKind.get(kind) ?? []), at]);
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

/** The SHA-256 DTLS fingerprint of a description, hex of 32 bytes; null: none, or two different ones. */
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

const gathered = (pc: RTCPeerConnection, ms = GATHER_MS): Promise<void> =>
    new Promise((resolve) => {
        if (pc.iceGatheringState === "complete") return resolve();
        const done = () => {
            clearTimeout(timer);
            pc.removeEventListener("icegatheringstatechange", changed);
            pc.removeEventListener("icecandidate", candidate);
            resolve();
        };
        const changed = () => pc.iceGatheringState === "complete" && done();
        const candidate = (event: Event) => (event as RTCPeerConnectionIceEvent).candidate === null && done();
        const timer = setTimeout(done, ms);
        pc.addEventListener("icegatheringstatechange", changed);
        pc.addEventListener("icecandidate", candidate);
    });

const configOf = (ice: IceServers): RTCConfiguration => ({
    iceServers: [...ice.stun.map((urls) => ({ urls })), ...ice.turn.map((turn) => ({ urls: turn.urls, username: turn.username, credential: turn.credential }))],
});

type Conn = {
    cid: string;
    pc: RTCPeerConnection;
    channel?: RTCDataChannel;
    open: boolean;
    over: boolean;
    /** What the plugin is told of this connection, one after the other: it hears `rtc_open` before any frame. */
    told: Promise<unknown>;
    queue: Uint8Array<ArrayBuffer>[];
    timer: ReturnType<typeof setTimeout>;
};

/** Begins, for as long as the page is shown as one account. Returns how to stop. */
export const startCarriers = (plugin: MailPlugin, deps: CarrierDeps): (() => void) => {
    const live = typeof RTCPeerConnection === "function" || !!deps.make;
    const make = deps.make ?? ((config: RTCConfiguration) => new RTCPeerConnection(config));
    const every = deps.every ?? ((ms: number, work: () => unknown) => ((timer) => () => clearInterval(timer))(setInterval(work, ms)));
    const onLeave =
        deps.onLeave ??
        ((leave: () => void) => {
            window.addEventListener("pagehide", leave);
            return () => window.removeEventListener("pagehide", leave);
        });
    const conns = new Map<string, Conn>();
    const quiet = () => undefined;
    let over = false;

    const end = (conn: Conn, tell: boolean) => {
        if (conn.over) return;
        conn.over = true;
        clearTimeout(conn.timer);
        if (conns.get(conn.cid) === conn) conns.delete(conn.cid);
        conn.queue = [];
        try {
            conn.channel?.close();
            conn.pc.close();
        } catch {
            // It is over either way.
        }
        if (tell) void conn.told.then(() => plugin.call(conn.open ? "rtc_closed" : "rtc_failed", { cid: conn.cid })).catch(quiet);
    };
    const say = (conn: Conn, what: () => Promise<unknown>) => {
        conn.told = conn.told.then(() => (conn.over ? undefined : what())).catch(quiet);
        return conn.told;
    };
    const drain = (conn: Conn) => {
        const channel = conn.channel;
        if (!channel || conn.over || channel.readyState !== "open") return;
        while (conn.queue.length && channel.bufferedAmount <= HIGH_WATER) {
            const frame = conn.queue.shift()!;
            try {
                channel.send(frame);
            } catch {
                return end(conn, true);
            }
        }
    };
    const wire = (conn: Conn, channel: RTCDataChannel) => {
        if (conn.channel || conn.over) return channel.close();
        conn.channel = channel;
        channel.binaryType = "arraybuffer";
        channel.bufferedAmountLowThreshold = LOW_WATER;
        const opened = () => {
            if (conn.open || conn.over) return;
            // (Of the descriptions IN USE: what was applied, never what was meant to be.)
            const mine = fingerprintOf((conn.pc.currentLocalDescription ?? conn.pc.localDescription)?.sdp);
            const theirs = fingerprintOf((conn.pc.currentRemoteDescription ?? conn.pc.remoteDescription)?.sdp);
            if (!mine || !theirs) return end(conn, true);
            clearTimeout(conn.timer);
            conn.open = true;
            void say(conn, () => plugin.call("rtc_open", { cid: conn.cid, fp_local: mine, fp_remote: theirs }));
        };
        channel.addEventListener("open", opened);
        channel.addEventListener("message", (event) => {
            const data: unknown = (event as MessageEvent).data;
            if (!(data instanceof ArrayBuffer)) return;
            if (data.byteLength > MAX_FRAME) return end(conn, true);
            if (!conn.open) return;
            const bytes = toHex(new Uint8Array(data));
            void say(conn, () => plugin.call("rtc_frame", { cid: conn.cid, bytes }));
        });
        channel.addEventListener("bufferedamountlow", () => drain(conn));
        channel.addEventListener("close", () => end(conn, true));
        channel.addEventListener("error", () => end(conn, true));
        if (channel.readyState === "open") opened();
    };

    // THE INTRODUCER, and the servers: both the dock's word. Outside the dock there is neither.
    const up = deps.peer.present().then(
        () => true,
        () => false,
    );
    const ice = up.then((is) => (is ? deps.peer.iceServers() : { stun: [], turn: [] })).then(configOf, () => configOf({ stun: [], turn: [] }));

    const begin = async (cid: string, offer: string | null) => {
        const old = conns.get(cid);
        if (old) end(old, false);
        let pc: RTCPeerConnection;
        try {
            if (!live) throw new Error("no RTCPeerConnection here");
            pc = make(await ice);
        } catch {
            return void plugin.call("rtc_failed", { cid }).catch(quiet);
        }
        const conn: Conn = { cid, pc, open: false, over: false, told: Promise.resolve(), queue: [], timer: setTimeout(() => end(conn, true), OPEN_MS) };
        conns.set(cid, conn);
        pc.addEventListener("connectionstatechange", () => {
            // ("disconnected" too: what is on its way goes by the mailbox, and a new connection costs nothing.)
            if (pc.connectionState === "failed" || pc.connectionState === "closed" || pc.connectionState === "disconnected") end(conn, true);
        });
        try {
            if (offer === null) {
                wire(conn, pc.createDataChannel(LABEL, { ordered: true }));
                await pc.setLocalDescription(await pc.createOffer());
            } else {
                pc.addEventListener("datachannel", (event) => {
                    const channel = (event as RTCDataChannelEvent).channel;
                    if (channel.label === LABEL) wire(conn, channel);
                    else channel.close();
                });
                await pc.setRemoteDescription({ type: "offer", sdp: offer });
                await pc.setLocalDescription(await pc.createAnswer());
            }
            await gathered(pc);
            const whole = pc.localDescription?.sdp;
            if (!whole || conn.over) return end(conn, true);
            const sdp = fitted(whole);
            await say(conn, () => plugin.call("rtc_local", { cid, sdp }));
        } catch {
            end(conn, true);
        }
    };

    const stops = [
        deps.peer.onMessage((message) => void plugin.call("peer_in", { from: message.from, instance: message.instance, bytes: toHex(message.data) }).catch(quiet)),
        plugin.on(
            "peer_send",
            ({ to, instance, bytes }) =>
                void deps.peer.send(to, fromHex(bytes), instance || undefined).catch((error: unknown) => {
                    const code = (error as { code?: unknown } | null)?.code;
                    if (!over && (code === "unreachable" || code === "no-instance")) void plugin.call("presence", { accounts: [{ account: to, online: false }] }).catch(quiet);
                }),
        ),
        plugin.on("rtc_offer", ({ cid }) => void begin(cid, null)),
        plugin.on("rtc_answer", ({ cid, sdp }) => void begin(cid, sdp)),
        plugin.on("rtc_accept", ({ cid, sdp }) => {
            const conn = conns.get(cid);
            if (conn) conn.pc.setRemoteDescription({ type: "answer", sdp }).catch(() => end(conn, true));
        }),
        plugin.on("rtc_send", ({ cid, bytes }) => {
            const conn = conns.get(cid);
            if (!conn || !conn.open) return;
            if (conn.queue.length >= MAX_QUEUED) return end(conn, true);
            conn.queue.push(new Uint8Array(fromHex(bytes)));
            drain(conn);
        }),
        plugin.on("rtc_close", ({ cid }) => {
            const conn = conns.get(cid);
            if (conn) end(conn, false);
        }),
        onLeave(() => [...conns.values()].forEach((conn) => end(conn, false))),
    ];
    // The plugin outlives a page: it is told at every start, and forgets the connections of the page before.
    // After that it has its turn now and then to say hello to this account's other devices (`presence` of nobody).
    void up
        .then((is) => (over ? undefined : plugin.call("intro_state", { up: is })))
        .catch(quiet)
        .then(() => {
            if (!over) stops.push(every(AGAIN_MS, () => void up.then((is) => (is && !over ? plugin.call("presence", { accounts: [] }) : undefined)).catch(quiet)));
        });
    return () => {
        over = true;
        stops.forEach((stop) => stop());
        [...conns.values()].forEach((conn) => end(conn, false));
    };
};
