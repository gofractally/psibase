// THE PROOF'S TRACKER. It stands in for the node-local tracker service of
// the design (section 4.1). What it does is all a tracker for this library
// does: it admits a socket on a host-signed pass, files it under the pass's
// manifest id, counts the peers there, hands each offer of an announce to
// another peer of the same video and carries the answer back. IT NEVER
// CARRIES MEDIA: it knows three kinds of message and drops the rest.
import http from "node:http";
import { acceptHeaders, frame, reader } from "./ws-min.mjs";
import { openPass } from "./lib/pass.mjs";

const MOST_MESSAGE = 65000;
const MOST_OFFERS = 10;
const INTERVAL_S = 20;

/** The rooms of a tracker, with no socket in them: `send` is the peer's own. */
export const rooms = () => {
    // manifest id -> info hash -> peer id -> { send }
    const byVideo = new Map();
    const said = { announces: 0, offers: 0, answers: 0, dropped: 0 };
    const room = (manifest, infoHash) => {
        let video = byVideo.get(manifest);
        if (!video) byVideo.set(manifest, (video = new Map()));
        let peers = video.get(infoHash);
        if (!peers) video.set(infoHash, (peers = new Map()));
        return peers;
    };
    /** One message of the socket `end`, which a pass bound to `manifest`. */
    const take = (end, manifest, message) => {
        const { action, info_hash, peer_id } = message ?? {};
        if (action !== "announce" || typeof info_hash !== "string" || info_hash.length > 64 || typeof peer_id !== "string" || peer_id.length > 64) return void said.dropped++;
        // A socket is one peer: it cannot speak as another.
        if (end.peer === undefined) end.peer = { id: peer_id, hashes: new Set() };
        if (end.peer.id !== peer_id) return void said.dropped++;
        const peers = room(manifest, info_hash);
        if (typeof message.to_peer_id === "string") {
            // An answer: to the one peer of THIS video that made the offer.
            const to = peers.get(message.to_peer_id);
            if (!to || typeof message.offer_id !== "string" || typeof message.answer?.sdp !== "string") return void said.dropped++;
            said.answers++;
            return to.send({ action: "announce", info_hash, peer_id, offer_id: message.offer_id, answer: { type: "answer", sdp: message.answer.sdp } });
        }
        if (message.event === "stopped") {
            peers.delete(peer_id);
            end.peer.hashes.delete(info_hash);
            return;
        }
        said.announces++;
        peers.set(peer_id, end);
        end.peer.hashes.add(info_hash);
        end.send({ action: "announce", info_hash, interval: INTERVAL_S, complete: 0, incomplete: peers.size });
        const offers = Array.isArray(message.offers) ? message.offers.slice(0, MOST_OFFERS) : [];
        const others = [...peers.entries()].filter(([id]) => id !== peer_id);
        // Each offer to a different peer, the choice turning with each announce.
        const from = others.length ? said.announces % others.length : 0;
        offers.slice(0, others.length).forEach((made, i) => {
            if (typeof made?.offer_id !== "string" || typeof made.offer?.sdp !== "string") return void said.dropped++;
            said.offers++;
            others[(from + i) % others.length][1].send({ action: "announce", info_hash, peer_id, offer_id: made.offer_id, offer: { type: "offer", sdp: made.offer.sdp } });
        });
    };
    const leave = (end, manifest) => {
        for (const hash of end.peer?.hashes ?? []) byVideo.get(manifest)?.get(hash)?.delete(end.peer.id);
    };
    return { take, leave, said, peersOf: (manifest) => [...(byVideo.get(manifest)?.values() ?? [])].reduce((n, peers) => n + peers.size, 0) };
};

/** A tracker on 127.0.0.1 that admits on passes signed by `hostKey`. */
export const startTracker = async (hostKey) => {
    const state = rooms();
    const used = new Set();
    const log = { admitted: [], refused: [] };
    const open = new Set();
    const server = http.createServer((_, response) => response.writeHead(426, { Upgrade: "websocket" }).end());
    server.on("upgrade", async (request, socket) => {
        const refuse = (why) => {
            log.refused.push(why);
            socket.end("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        };
        const accept = acceptHeaders(request);
        if (!accept) return refuse("not an upgrade");
        const pass = await openPass(hostKey, new URL(request.url, "http://x").searchParams.get("pass"), Date.now());
        if (!pass) return refuse("no pass, or not the host's, or ended");
        // ONE PASS, ONE SOCKET.
        if (used.has(pass.id)) return refuse("pass used already");
        used.add(pass.id);
        log.admitted.push({ account: pass.account, charged: pass.charged, manifest: pass.manifest });
        socket.write(accept);
        open.add(socket);
        const end = { send: (message) => socket.writable && socket.write(frame(1, Buffer.from(JSON.stringify(message)))) };
        const feed = reader(MOST_MESSAGE);
        const close = () => {
            state.leave(end, pass.manifest);
            open.delete(socket);
            socket.destroy();
        };
        socket.on("data", (bytes) => {
            for (const got of feed(bytes)) {
                if (got.ping) socket.write(frame(10, got.ping));
                else if (got.text !== undefined) {
                    let message = null;
                    try {
                        message = JSON.parse(got.text);
                    } catch {}
                    state.take(end, pass.manifest, message);
                } else return close();
            }
        });
        socket.on("close", close);
        socket.on("error", close);
    });
    await new Promise((done) => server.listen(0, "127.0.0.1", done));
    return { address: `ws://127.0.0.1:${server.address().port}`, state, log, close: () => new Promise((done) => ([...open].forEach((socket) => socket.destroy()), server.close(done))) };
};
