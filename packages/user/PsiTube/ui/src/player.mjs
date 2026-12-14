// THE PLAYER (DESIGN.md, 3): hls.js fed from blocks the plugin read at
// the host, and, ONLY WHEN THE PERSON TURNED SHARING ON, the sharing
// library between viewers of the same video.
//
// SHARING OFF: the sharing library is not even loaded (merely importing
// it makes one RTCPeerConnection), no socket is opened and no pass is
// asked for. Every block comes through `block`.
// SHARING ON: the library is imported then, told OUR tracker and nothing
// else (no public tracker, no STUN or TURN server of anybody's), and
// admitted there by a pass the host signs for this account.
import Hls from "../vendor/hls.mjs";
import { cidText } from "/common/common-lib.js";
import { answerBlocks, checkedBlocks, cidOfAddress, fromHex, toHex } from "./blocks.mjs";
import { blockLoader } from "./block-loader.mjs";
import { turnIfNeeded } from "./turn.mjs";
import { PLAYER } from "./words.mjs";

/** The tracker of the network whose PsiTube page this is: `wss://x-swarm.<the network's host>/v1/socket`. Never `ws:`. */
export const trackerOf = (location) => {
    const [first, ...rest] = location.host.split(".");
    if (first !== "psitube" || rest.length === 0) throw new Error("not PsiTube's own address");
    return `wss://x-swarm.${rest.join(".")}/v1/socket`;
};

/**
 * Tells `dropped(address, opened)` when a socket to `tracker` closes. The
 * sharing library says nothing of its tracker socket (it only tries the
 * same address again), so the page watches the sockets it lets the library
 * open; a socket to anywhere else is made untouched. Returns what undoes it.
 */
export const watchTracker = (win, tracker, dropped) => {
    const Real = win.WebSocket;
    const Watched = function (address, protocols) {
        const socket = protocols === undefined ? new Real(address) : new Real(address, protocols);
        if (String(address).startsWith(`${tracker}?`)) {
            let opened = false;
            socket.addEventListener("open", () => (opened = true));
            socket.addEventListener("close", () => dropped(String(address), opened));
        }
        return socket;
    };
    Watched.prototype = Real.prototype;
    for (const name of ["CONNECTING", "OPEN", "CLOSING", "CLOSED"]) Watched[name] = Real[name];
    win.WebSocket = Watched;
    return () => {
        if (win.WebSocket === Watched) win.WebSocket = Real;
    };
};

/**
 * `plugin`: the page's client plugin (`call`). Answers the page's `play`
 * hook: `play(video, { sharing, frame }, tell) -> stop()`. `tell({ played,
 * peers })` as segments arrive; `tell({ fault })` when it cannot play.
 * `seen` (tests): told the engine's events.
 */
export const player = (plugin, { win = window, seen = () => {} } = {}) => (record, { sharing, frame }, tell) => {
    const video = win.document.createElement("video");
    video.controls = true;
    video.playsInline = true;
    video.autoplay = true;
    const screen = win.document.createElement("div");
    screen.className = "screen";
    screen.append(video);
    frame.replaceChildren(screen);
    frame.dataset.sharing = sharing ? "on" : "off";
    // (The plugin's `video` is a number; the page's record carries the id as text.)
    const id = Number(record.id);
    let stopped = false;
    let hls = null;
    let restore = () => {};
    // WHAT THE HOST SENT IS WHAT `block` FETCHED, not what the library reports: a segment the host
    // sent counts as the host's (the reader paid for it) even if a peer began it or its request was dropped.
    const host = new Set();
    const peers = new Set();
    const segment = (cid, source) => {
        if (cid === null) return;
        (source === "p2p" ? peers : host).add(cid);
        const shared = [...peers].filter((one) => !host.has(one)).length;
        tell({ played: host.size + shared, peers: shared });
    };
    // THE ONE FUNCTION THAT REACHES THE HOST FOR A BLOCK: the plugin's `block`, checked here again.
    const checked = checkedBlocks(async (cid) => fromHex(await plugin.call("block", { video: id, cid: toHex(cid) })));
    // WHY THE LAST BLOCK DID NOT COME is kept for the person: the player's own word for it ("fragLoadError") says nothing
    // of what the host or the plugin said (no room at the host, not allowed, not the block asked for).
    let why = "";
    // (The init block's id, once the playlist is had.)
    let first = null;
    const block = async (cid) => {
        try {
            const bytes = await checked(cid);
            // A VIDEO WHOSE INIT SAYS "TURN THE PICTURES", in a browser that does not: the page turns them (turn.mjs).
            if (cid === first) void turnIfNeeded(win, screen, video, bytes, PLAYER, () => !stopped);
            return bytes;
        } catch (error) {
            why = String(error?.message ?? error);
            throw error;
        }
    };

    const start = async () => {
        const playing = await plugin.call("play", { video: id, origin: win.location.origin });
        if (stopped) return;
        const playlist = win.URL.createObjectURL(new win.Blob([playing.playlist], { type: "application/vnd.apple.mpegurl" }));
        const init = /#EXT-X-MAP:URI="([^"]+)"/.exec(playing.playlist)?.[1] ?? "";
        first = cidOfAddress(init);
        if (!sharing) {
            hls = new Hls({ loader: blockLoader(block, (cid) => cidOfAddress(init) === cid || segment(cid, "http"), Hls.DefaultConfig.loader) });
        } else {
            const [{ HlsJsP2PEngine }, { engineConfig, outsideAddresses }] = await Promise.all([import("../vendor/p2p-hlsjs.mjs"), import("./p2p-config.mjs")]);
            if (stopped) return;
            const tracker = trackerOf(win.location);
            const manifest = cidText(fromHex(record.manifest));
            const pass = () => plugin.call("swarm_pass", { video: id });
            const swarm = { tracker, pass: await pass(), stun: [] };
            if (stopped) return;
            restore = answerBlocks(win, async (cid) => {
                const bytes = await block(cid);
                segment(cid, "http");
                return bytes;
            });
            const core = engineConfig({ sharing: true, swarm, manifest });
            // (How often a peer's bytes failed the check is kept on the frame: `data-refused`.)
            const checked = core.validateP2PSegment;
            let refused = 0;
            core.validateP2PSegment = async (...given) => {
                const ok = await checked(...given);
                if (!ok) frame.dataset.refused = String(++refused);
                return ok;
            };
            hls = new (HlsJsP2PEngine.injectMixin(Hls))({
                // What the library leaves to hls.js itself (the init block) is asked of `block` too.
                loader: blockLoader(block, () => {}, Hls.DefaultConfig.loader),
                p2p: {
                    core,
                    onHlsJsCreated(made) {
                        const engine = made.p2pEngine;
                        engine.addEventListener("onSegmentLoaded", (d) => d.downloadSource === "p2p" && segment(cidOfAddress(d.segment.url), "p2p"));
                        // A PASS IS ONE SOCKET, and the library tries a closed socket's address again:
                        // when the tracker's socket closes, the swarm is left and joined again with a new
                        // pass (the library reads its tracker only when it joins). The peers of the old
                        // socket are let go with it. At once after a socket that was open; after one that
                        // never opened, no sooner than 5 s, doubling to a minute.
                        let asking = false;
                        let wait = 0;
                        const unwatch = watchTracker(win, tracker, async (_address, opened) => {
                            seen("tracker-closed", opened);
                            if (asking || stopped) return;
                            asking = true;
                            try {
                                if (opened) wait = 0;
                                else if (wait) await new Promise((done) => win.setTimeout(done, wait));
                                wait = opened ? 0 : Math.min(60000, Math.max(5000, wait * 2));
                                const next = engineConfig({ sharing: true, swarm: { tracker, pass: await pass(), stun: [] }, manifest });
                                if (stopped) return;
                                engine.applyDynamicConfig({ core: { isP2PDisabled: true } });
                                engine.applyDynamicConfig({ core: { isP2PDisabled: false, announceTrackers: next.announceTrackers } });
                            } catch {
                                // No pass (the host refused, or is not reached): the video goes on from the host.
                            } finally {
                                asking = false;
                            }
                        });
                        const undo = restore;
                        restore = () => (unwatch(), undo());
                        for (const name of ["onPeerConnect", "onPeerClose", "onChunkUploaded", "onSegmentError"]) engine.addEventListener(name, (d) => seen(name, d));
                    },
                },
            });
            // What the library will really use, its own defaults merged in: nothing but this origin and our tracker.
            const outside = outsideAddresses(hls.p2pEngine.getConfig(), [win.location.origin, tracker]);
            if (outside.length) throw new Error(`the sharing configuration names ${outside.join(", ")}`);
        }
        hls.on(Hls.Events.ERROR, (_, data) => data.fatal && tell({ fault: why ? `${why} (${data.details})` : `${data.type}: ${data.details}` }));
        hls.loadSource(playlist);
        hls.attachMedia(video);
    };
    start().catch((error) => stopped || tell({ fault: String(error?.message ?? error) }));
    return () => {
        stopped = true;
        restore();
        hls?.destroy();
        screen.remove();
    };
};
