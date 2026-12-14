import test from "node:test";
import assert from "node:assert/strict";
import { rooms } from "../tracker.mjs";
import { acceptHeaders, frame, reader } from "../ws-min.mjs";

const end = () => {
    const got = [];
    return { got, send: (m) => got.push(m) };
};
const announce = (peer_id, offers = [], more = {}) => ({ action: "announce", info_hash: "H", peer_id, numwant: offers.length, offers: offers.map((offer_id) => ({ offer_id, offer: { type: "offer", sdp: `sdp of ${offer_id}` } })), ...more });

test("an offer goes to a peer of the same video and to no other video's", () => {
    const t = rooms();
    const [a, b, c] = [end(), end(), end()];
    t.take(a, "video-1", announce("A"));
    t.take(c, "video-2", announce("C"));
    assert.deepEqual(a.got, [{ action: "announce", info_hash: "H", interval: 20, complete: 0, incomplete: 1 }]);
    // B names the same info hash as C does, in another video: it reaches A only.
    t.take(b, "video-1", announce("B", ["o1", "o2"]));
    assert.equal(b.got[0].incomplete, 2);
    assert.deepEqual(a.got[1], { action: "announce", info_hash: "H", peer_id: "B", offer_id: "o1", offer: { type: "offer", sdp: "sdp of o1" } });
    assert.equal(a.got.length, 2, "one offer a peer: the second has nobody to go to");
    assert.equal(c.got.length, 1, "the other video's peer got nothing");
    assert.equal(t.peersOf("video-1"), 2);
});

test("an answer goes back to the offerer alone", () => {
    const t = rooms();
    const [a, b, c] = [end(), end(), end()];
    t.take(a, "v", announce("A"));
    t.take(c, "v", announce("C"));
    t.take(b, "v", announce("B", ["o1"]));
    t.take(a, "v", { action: "announce", info_hash: "H", peer_id: "A", to_peer_id: "B", offer_id: "o1", answer: { type: "answer", sdp: "answer sdp" } });
    assert.ok(![...a.got, ...c.got].some((m) => m.answer), "and to nobody else in the room");
    assert.deepEqual(b.got.at(-1), { action: "announce", info_hash: "H", peer_id: "A", offer_id: "o1", answer: { type: "answer", sdp: "answer sdp" } });
    t.take(a, "v", { action: "announce", info_hash: "H", peer_id: "A", to_peer_id: "nobody", offer_id: "o1", answer: { type: "answer", sdp: "x" } });
    assert.equal(t.said.dropped, 1);
});

test("a socket is one peer, and only the three messages are carried", () => {
    const t = rooms();
    const [a, b] = [end(), end()];
    t.take(a, "v", announce("A"));
    t.take(b, "v", announce("B"));
    t.take(b, "v", announce("A", ["o9"]));
    assert.equal(a.got.length, 1, "B speaking as A reached nobody");
    // And B did not TAKE A's place: what is sent to A still reaches A's socket and not B's.
    const c = end();
    t.take(c, "v", { action: "announce", info_hash: "H", peer_id: "C", to_peer_id: "A", offer_id: "o1", answer: { type: "answer", sdp: "sdp" } });
    assert.equal(a.got.at(-1)?.answer?.sdp, "sdp", "an answer for A went to A");
    assert.ok(!b.got.some((m) => m.answer), "and not to the socket that spoke as A");
    for (const junk of [null, 7, { action: "scrape", info_hash: "H", peer_id: "B" }, { action: "announce", peer_id: "B" }, { action: "announce", info_hash: "H", peer_id: "B", media: "x".repeat(100) }]) t.take(b, "v", junk);
    assert.equal(a.got.length, 2, "nothing of it was passed on (the last is an announce and carries only its known members)");
    t.take(b, "v", announce("B", [], { event: "stopped" }));
    assert.equal(t.peersOf("v"), 1);
    t.leave(a, "v");
    assert.equal(t.peersOf("v"), 0);
});

const masked = (opcode, text, fin = true) => {
    const payload = Buffer.from(text);
    const mask = Buffer.from([1, 2, 3, 4]);
    const head = payload.length < 126 ? Buffer.from([(fin ? 0x80 : 0) | opcode, 0x80 | payload.length]) : Buffer.from([(fin ? 0x80 : 0) | opcode, 0x80 | 126, payload.length >> 8, payload.length & 255]);
    return Buffer.concat([head, mask, payload.map((b, i) => b ^ mask[i & 3])]);
};

test("websocket framing: whole, split, in parts, too large, unmasked", () => {
    const feed = reader(1000);
    assert.deepEqual(feed(masked(1, "hello")), [{ text: "hello" }]);
    const long = masked(1, "x".repeat(300));
    assert.deepEqual(feed(long.subarray(0, 7)), []);
    assert.deepEqual(feed(long.subarray(7)), [{ text: "x".repeat(300) }]);
    assert.deepEqual(feed(Buffer.concat([masked(1, "ab", false), masked(0, "cd")])), [{ text: "abcd" }]);
    assert.deepEqual(feed(masked(8, "")), [{ close: true }]);
    assert.deepEqual(reader(100)(masked(1, "x".repeat(300))), [{ fault: "too large" }]);
    assert.deepEqual(reader(100)(frame(1, Buffer.from("unmasked"))), [{ fault: "not a client's frame" }]);
    assert.deepEqual(reader(100)(masked(2, "binary")), [{ fault: "not text" }]);
});

test("the handshake's answer is the standard's own example", () => {
    const answer = acceptHeaders({ method: "GET", headers: { upgrade: "websocket", "sec-websocket-key": "dGhlIHNhbXBsZSBub25jZQ==" } });
    assert.match(answer, /Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK\+xOo=\r\n/);
    assert.equal(acceptHeaders({ method: "GET", headers: {} }), null);
});
