// THE TRACKER ON A RUNNING NODE, spoken to as a viewer's page speaks to it:
// real sockets, real passes signed by a scratch host key whose public half
// the scratch chain's Hosts registry has.
//   node tracker.mjs <port> <root host name> <swarm_pass tool> <file with the scratch host's secret (hex)> <the scratch CA's certificate (pem)>
// OVER TLS ONLY (wss): a node answers no plain HTTP on a TCP port. The
// node is reached at 127.0.0.1 with the service's name as the TLS server
// name and in `Host`, so that no name needs resolving; its certificate is
// checked against the scratch CA given, which is in no keychain.
import crypto from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { execFileSync } from "node:child_process";

const [port, root, tool, secretFile, caFile] = process.argv.slice(2);
if (!port || !root || !tool || !secretFile || !caFile) {
    console.error("usage: node tracker.mjs <port> <root host name> <swarm_pass tool> <file with the scratch host's secret (hex)> <the scratch CA's certificate (pem)>");
    process.exit(2);
}
const ca = fs.readFileSync(caFile);
/** How a service of the node is reached: TLS to 127.0.0.1 under the service's own name. */
const at = (service) => ({ host: "127.0.0.1", port, ca, servername: `${service}.${root}` });
const secret = fs.readFileSync(secretFile, "utf8").trim();
let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const manifest = (seed) => hex(Buffer.concat([Buffer.from([1, 0x55, 0x12, 0x20]), crypto.createHash("sha256").update(seed).digest()]));
/** The network's id, as any service of the node answers it (`/common/chainid`). */
const chainId = await new Promise((resolve, reject) =>
    https
        .get({ ...at("transact"), path: "/common/chainid", headers: { Host: `transact.${root}` } }, (reply) => {
            let text = "";
            reply.on("data", (part) => (text += part)).on("end", () => resolve(JSON.parse(text).toLowerCase()));
        })
        .on("error", reject),
);
const pass = ({ video, account = "alice", host = "hosta", key = secret, life = 20000, id = hex(crypto.randomBytes(16)), chain = chainId }) =>
    execFileSync(tool, ["pass", key, host, manifest(video), account, String(Date.now() + life), id, chain], { encoding: "utf8" }).trim();

/** A socket to the tracker. Resolves `{ status }` when refused, or an open end with `got` (the messages received). */
const open = (query) =>
    new Promise((resolve, reject) => {
        const request = https.request({
            ...at("x-swarm"),
            path: `/v1/socket${query}`,
            headers: { Host: `x-swarm.${root}`, Upgrade: "websocket", Connection: "Upgrade", "Sec-WebSocket-Version": "13", "Sec-WebSocket-Key": crypto.randomBytes(16).toString("base64") },
        });
        request.on("response", (response) => (response.resume(), resolve({ status: response.statusCode })));
        request.on("error", reject);
        request.on("upgrade", (response, socket) => {
            const end = { status: response.statusCode, got: [], closed: false };
            let held = Buffer.alloc(0);
            socket.on("data", (bytes) => {
                held = Buffer.concat([held, bytes]);
                for (;;) {
                    if (held.length < 2) return;
                    let n = held[1] & 127;
                    let at = 2;
                    if (n === 126) (n = held.readUInt16BE(2)), (at = 4);
                    else if (n === 127) (n = Number(held.readBigUInt64BE(2))), (at = 10);
                    if (held.length < at + n) return;
                    const [opcode, payload] = [held[0] & 15, held.subarray(at, at + n)];
                    held = held.subarray(at + n);
                    if (opcode === 1) end.got.push(JSON.parse(payload.toString()));
                    else if (opcode === 8) end.closed = true;
                }
            });
            socket.on("close", () => (end.closed = true));
            socket.on("error", () => (end.closed = true));
            const frame = (opcode, text) => {
                const payload = Buffer.from(text);
                const mask = crypto.randomBytes(4);
                const head = payload.length < 126 ? Buffer.from([0x80 | opcode, 0x80 | payload.length]) : Buffer.from([0x80 | opcode, 0x80 | 126, payload.length >> 8, payload.length & 255]);
                socket.write(Buffer.concat([head, mask, payload.map((b, i) => b ^ mask[i & 3])]));
            };
            end.say = (message) => frame(1, typeof message === "string" ? message : JSON.stringify(message));
            end.binary = (text) => frame(2, text);
            end.end = () => socket.destroy();
            resolve(end);
        });
        request.end();
    });
const until = async (what, done, ms = 5000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) if (done()) return true;
    console.log(`     (waited ${ms} ms for ${what})`);
    return false;
};
const announce = (peer_id, offers = [], more = {}) => ({ action: "announce", info_hash: "ROOM", peer_id, numwant: offers.length, offers: offers.map((offer_id) => ({ offer_id, offer: { type: "offer", sdp: `sdp of ${offer_id}` } })), ...more });
const offersTo = (end) => end.got.filter((m) => m.offer);
const answersTo = (end) => end.got.filter((m) => m.answer);

// 1. Who is let in.
check((await open("")).status === 403, "no pass: refused (403)");
check((await open("?pass=00")).status === 403, "what is no pass: refused");
check((await open(`?pass=${pass({ video: "v1", key: hex(crypto.randomBytes(32)) })}`)).status === 403, "a pass another key signed: refused");
check((await open(`?pass=${pass({ video: "v1", host: "prod" })}`)).status === 403, "a pass naming an account that is no host with a key: refused");
check((await open(`?pass=${pass({ video: "v1", chain: hex(crypto.randomBytes(32)) })}`)).status === 403, "a pass the host signed for another network: refused");
// THE HOST'S CLOCK AND THIS NODE'S MAY DIFFER BY 30 s EACH WAY: a pass whose host is that far behind or ahead admits;
// past that, either way, it does not.
check((await open(`?pass=${pass({ video: "v1", life: -40000 })}`)).status === 403, "a pass that ended 40 s ago: refused");
check((await open(`?pass=${pass({ video: "v1", life: 120000 })}`)).status === 403, "a pass good for longer than a pass may be: refused");
const behind = pass({ video: "skew", account: "skewa", life: -20000 });
const late = await open(`?pass=${behind}`);
check(late.status === 101, "a pass whose host's clock is 20 s behind this node's (ended 20 s ago by ours): admitted");
check((await open(`?pass=${pass({ video: "skew", account: "skewb", life: 50000 })}`)).status === 101, "a pass whose host's clock is 20 s ahead (good for 50 s by ours): admitted");
// A used pass is remembered past its own end, for as long as the tolerance still admits it.
check((await open(`?pass=${behind}`)).status === 403, "that pass a second time, after its own end: refused (remembered for the tolerance too)");
const once = pass({ video: "v1" });
const a = await open(`?pass=${once}`);
check(a.status === 101 && typeof a.say === "function", "the host's pass: admitted (101)");
check((await open(`?pass=${once}`)).status === 403, "the same pass a second time: refused (one pass, one socket)");

// 2. Two viewers of one video: an offer goes over, the answer comes back, to those two and nobody else.
const b = await open(`?pass=${pass({ video: "v1", account: "bob" })}`);
const c = await open(`?pass=${pass({ video: "v2", account: "carol" })}`); // ANOTHER video, the same room name
a.say(announce("A"));
c.say(announce("C"));
await until("A's and C's announce answered", () => a.got.length === 1 && c.got.length === 1);
check(a.got[0]?.interval === 60 && a.got[0]?.incomplete === 1 && c.got[0]?.incomplete === 1, `an announce is answered with the interval and the room's count: A alone in its video (${JSON.stringify(a.got[0])}), C alone in its`);
b.say(announce("B", ["o1"], { media: "x".repeat(300) }));
await until("B's offer at A", () => offersTo(a).length === 1);
check(JSON.stringify(offersTo(a)[0]) === JSON.stringify({ action: "announce", info_hash: "ROOM", peer_id: "B", offer_id: "o1", offer: { type: "offer", sdp: "sdp of o1" } }), "B's offer reached A, with the known members and no other");
check(b.got[0]?.incomplete === 2, "B was told there are two in the room");
a.say({ action: "announce", info_hash: "ROOM", peer_id: "A", to_peer_id: "B", offer_id: "o1", answer: { type: "answer", sdp: "answer sdp" } });
await until("A's answer at B", () => answersTo(b).length === 1);
check(JSON.stringify(answersTo(b)[0]) === JSON.stringify({ action: "announce", info_hash: "ROOM", peer_id: "A", offer_id: "o1", answer: { type: "answer", sdp: "answer sdp" } }), "A's answer reached B");
await sleep(300);
check(offersTo(c).length === 0 && answersTo(c).length === 0 && c.got.length === 1, "C, in another video under the same room name, received nothing of it");

// 3. A socket of one video cannot reach another video's peers, nor speak as another peer.
c.say(announce("C", ["x1"]));
c.say({ action: "announce", info_hash: "ROOM", peer_id: "C", to_peer_id: "A", offer_id: "o1", answer: { type: "answer", sdp: "from another video" } });
b.say(announce("A", ["o9"])); // B speaking as A
await sleep(500);
check(offersTo(a).length === 1 && answersTo(a).length === 0 && offersTo(b).length === 0, "C's offer and C's answer for A reached nobody in A's video");
check(!a.got.some((m) => m.offer_id === "o9") && b.got.length === 2, "B speaking as A reached nobody and was answered nothing");
a.say({ action: "announce", info_hash: "ROOM", peer_id: "A", to_peer_id: "B", offer_id: "o2", answer: { type: "answer", sdp: "second" } });
await until("an answer for B still reaching B", () => answersTo(b).length === 2);
check(answersTo(b).length === 2, "and B did not lose its place by it: an answer for B still reaches B");

// 4. What is not one of the three messages is dropped; what is no text frame closes the socket.
for (const junk of ["not json", { action: "scrape", info_hash: "ROOM", peer_id: "A" }, { action: "announce", peer_id: "A" }]) a.say(junk);
await sleep(300);
check(a.got.length === 2 && !a.closed, "junk in text frames: dropped, nothing answered, the socket stays");
c.binary("bytes");
check(await until("C closed", () => c.closed), "a binary frame: the socket is closed");

// 5. Leaving: a closed socket is out of its room; "stopped" too.
b.end();
await sleep(500);
const d = await open(`?pass=${pass({ video: "v1", account: "dave" })}`);
d.say(announce("D", ["o5"]));
await until("D's offer at A", () => a.got.some((m) => m.offer_id === "o5"));
check(d.got[0]?.incomplete === 2 && a.got.some((m) => m.offer_id === "o5"), `after B's socket closed the room is A and D (${d.got[0]?.incomplete}), and D's offer went to A`);
a.say(announce("A", [], { event: "stopped" }));
await sleep(300);
d.say(announce("D", ["o6"]));
await until("D's second announce answered", () => d.got.length === 2);
check(d.got[1]?.incomplete === 1 && !a.got.some((m) => m.offer_id === "o6"), "after A said stopped, D is alone and its offer goes nowhere");

// 6. An account's sockets are bounded (4); a fifth is refused, with a good pass.
const many = [];
for (let n = 0; n < 4; n++) many.push(await open(`?pass=${pass({ video: `m${n}`, account: "erin" })}`));
check(many.every((end) => end.status === 101), "four sockets of one account: admitted");
check((await open(`?pass=${pass({ video: "m5", account: "erin" })}`)).status === 429, "a fifth: refused (429)");
many[0].end();
await sleep(500);
check((await open(`?pass=${pass({ video: "m5", account: "erin" })}`)).status === 101, "after one closed, the next is admitted");

// 7. The allowance: a burst of 20, then messages are dropped until it fills again.
const f = await open(`?pass=${pass({ video: "rate", account: "frank" })}`);
for (let n = 0; n < 40; n++) f.say(announce("F"));
await sleep(1500);
check(f.got.length >= 20 && f.got.length <= 26 && !f.closed, `40 announces at once: ${f.got.length} answered (the burst of 20 and what two a second added), the rest dropped`);

console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
