// THE PROOF'S PAGE: what the PsiTube player does, with the test's switches
// in the address where the real page has the person's setting.
//   ?manifest=<cid>  the video      &sharing=1|0  the person's setting
//   &urgent=<s>      the buffer below which the host is asked at once
//   &ahead=<s>       how far hls.js buffers ahead
//   &lying=1         TEST ONLY: this page does not check what its "host"
//                    sends, so that it holds wrong bytes and gives them on
import Hls from "hls.js";
import { BLOCK_PREFIX, cidOfAddress, isBlock } from "/lib/verify.mjs";
import { manifestCode } from "/lib/manifest.mjs";
import { blockLoader } from "/block-loader.mjs";

const params = new URLSearchParams(location.search);
const manifestId = params.get("manifest");
const sharing = params.get("sharing") === "1";
const lying = params.get("lying") === "1";

const stats = (window.stats = {
    sharing, state: "starting", fault: null,
    host_bytes: 0, peer_bytes: 0, sent_bytes: 0,
    segments: [], errors: [], peers_connected: 0, peers_closed: 0, tracker_errors: [],
    host_checked: 0, host_refused: 0, peer_checked: 0, peer_passed: [], peer_refused: [], peer_errors: [], config_outside: null, duration: 0,
});

// THE SEAM OF SECTION 3.2: ONE FUNCTION reaches the host for a block. In
// PsiTube it asks the plugin; here it asks the stand-in host. Either way a
// WHOLE block is checked against its id before anything else sees it.
const network = window.fetch.bind(window);
const block = async (cid, signal) => {
    const answer = await network(`${BLOCK_PREFIX}${cid}`, { signal });
    if (answer.status !== 200) throw new Error(`the host answered ${answer.status}`);
    const bytes = new Uint8Array(await answer.arrayBuffer());
    stats.host_checked++;
    if (!lying && !(await isBlock(cid, bytes))) {
        stats.host_refused++;
        throw new Error("not the block");
    }
    return bytes;
};

// WITH SHARING ON the library asks for a segment with `window.fetch` and
// has no hook for another way: a request for a block's name under the
// page's own origin is answered from `block`; any other request passes
// through untouched. A request with a Range (the library going on from a
// peer's bytes) is answered with that part of the checked block.
const answerLibrary = () => {
    window.fetch = async (input, init) => {
        const request = input instanceof Request ? input : new Request(input, init);
        const url = new URL(request.url);
        if (url.origin !== location.origin || !url.pathname.startsWith(BLOCK_PREFIX)) return network(input, init);
        const cid = cidOfAddress(request.url);
        if (cid === null || request.method !== "GET") return new Response(null, { status: 400 });
        let bytes;
        try {
            bytes = await block(cid, request.signal);
        } catch (error) {
            if (error?.name === "AbortError") throw error;
            return new Response(null, { status: 502, statusText: "not the block" });
        }
        const headers = { "Content-Type": "application/octet-stream" };
        const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.get("Range") ?? "");
        if (!range) return new Response(bytes, { status: 200, headers: { ...headers, "Content-Length": `${bytes.length}` } });
        const from = Number(range[1]);
        const to = range[2] === "" ? bytes.length - 1 : Math.min(Number(range[2]), bytes.length - 1);
        if (from > to) return new Response(null, { status: 416, headers: { "Content-Range": `bytes */${bytes.length}` } });
        return new Response(bytes.subarray(from, to + 1), { status: 206, headers: { ...headers, "Content-Range": `bytes ${from}-${to}/${bytes.length}`, "Content-Length": `${to - from + 1}` } });
    };
};

// ONE SEAM for where peers are found and what admits this viewer there.
// In PsiTube: the plugin asks the host for a pass. With sharing off it is
// never called.
const swarmEntry = async () => (await network(`/pass?manifest=${manifestId}`)).json();

try {
    const bytes = await block(manifestId);
    // The manifest is pssz, opened and checked by PsiTube's own code (psitube-core, built for a browser;
    // the plugin's part in PsiTube). The module is this page's own file, not a block.
    const code = await manifestCode(await (await network("/dist/manifest.wasm")).arrayBuffer());
    const manifest = code.open(manifestId, bytes);
    const playlist = URL.createObjectURL(new Blob([manifest.playlist(location.origin)], { type: "application/vnd.apple.mpegurl" }));

    const ahead = Number(params.get("ahead") ?? 30);
    let hls;
    if (!sharing) {
        // OFF: plain hls.js. THE SHARING LIBRARY IS NOT EVEN LOADED: merely importing it makes one
        // RTCPeerConnection (a probe of the browser at module load, webrtc-utils.ts; it gathers no
        // candidates and sends nothing, but "off" here means none at all).
        hls = new Hls({
            maxBufferLength: ahead,
            maxMaxBufferLength: ahead,
            loader: blockLoader(block, (cid, bytes) => {
                if (cid === manifest.init) return;
                stats.host_bytes += bytes;
                stats.segments.push({ cid, source: "http", bytes });
            }, Hls.DefaultConfig.loader),
        });
        stats.config_outside = [];
    } else {
        const { HlsJsP2PEngine } = await import("p2p-media-loader-hlsjs");
        const { engineConfig, outsideAddresses } = await import("/lib/p2p-config.mjs");
        const swarm = await swarmEntry();
        const core = { ...engineConfig({ sharing, swarm, manifest: manifestId }), urgentBufferThreshold: Number(params.get("urgent") ?? 10) };
        // For the test's eyes only: the check's own answer is passed on unchanged.
        const check = core.validateP2PSegment;
        core.validateP2PSegment = async (address, range, data) => {
            const ok = await check(address, range, data);
            stats.peer_checked++;
            (ok ? stats.peer_passed : stats.peer_refused).push(cidOfAddress(address));
            return ok;
        };
        answerLibrary();
        const HlsWithP2P = HlsJsP2PEngine.injectMixin(Hls);
        hls = new HlsWithP2P({
            maxBufferLength: ahead,
            maxMaxBufferLength: ahead,
            // What the library leaves to hls.js itself (the init block) is asked of `block` too.
            loader: blockLoader(block, () => {}, Hls.DefaultConfig.loader),
            p2p: {
                core,
                onHlsJsCreated(made) {
                    const engine = made.p2pEngine;
                    engine.addEventListener("onChunkDownloaded", (bytes, source) => (source === "p2p" ? (stats.peer_bytes += bytes) : (stats.host_bytes += bytes)));
                    engine.addEventListener("onChunkUploaded", (bytes) => (stats.sent_bytes += bytes));
                    engine.addEventListener("onSegmentLoaded", (d) => stats.segments.push({ cid: cidOfAddress(d.segment.url), source: d.downloadSource, bytes: d.bytesLength }));
                    engine.addEventListener("onSegmentError", (d) => stats.errors.push({ cid: cidOfAddress(d.segment.url), source: d.downloadSource, type: d.error?.type, peer: d.peerId ?? null }));
                    engine.addEventListener("onPeerConnect", () => stats.peers_connected++);
                    engine.addEventListener("onPeerClose", () => stats.peers_closed++);
                    engine.addEventListener("onPeerError", (d) => stats.peer_errors.push(d.error?.type));
                    engine.addEventListener("onTrackerError", (d) => stats.tracker_errors.push(String(d.error?.message ?? d.error)));
                },
            },
        });
        // What the library will really use, its own defaults merged in: nothing but this origin and the tracker.
        stats.config_outside = outsideAddresses(hls.p2pEngine.getConfig(), [location.origin, swarm.tracker]);
        if (stats.config_outside.length) throw new Error(`the configuration names ${stats.config_outside.join(", ")}`);
    }

    const video = document.getElementById("video");
    hls.on(Hls.Events.ERROR, (_, data) => data.fatal && ((stats.fault = `${data.type}: ${data.details}: ${data.error?.stack ?? data.error?.message ?? ""}`.slice(0, 600)), (stats.state = "failed")));
    hls.loadSource(playlist);
    hls.attachMedia(video);
    video.addEventListener("ended", () => (stats.state = "ended"));
    setInterval(() => {
        stats.time = video.currentTime;
        stats.duration = video.duration || 0;
        stats.buffered = video.buffered.length ? video.buffered.end(video.buffered.length - 1) : 0;
        const mb = (n) => (n / 1e6).toFixed(1);
        document.getElementById("cost").textContent = sharing
            ? `From the host: ${mb(stats.host_bytes)} MB (you pay) · From viewers: ${mb(stats.peer_bytes)} MB (free) · Sent to viewers: ${mb(stats.sent_bytes)} MB`
            : `From the host: ${mb(stats.host_bytes)} MB (you pay) · Sharing with viewers is off`;
    }, 200);
    stats.state = "playing";
    await video.play();
} catch (error) {
    stats.fault = String(error?.message ?? error);
    stats.state = "failed";
}
