// THE TRACKER ON A RUNNING NODE, spoken to as a viewer's page speaks to it:
// real sockets, and REAL PASSES: each is asked of the host's door
// (`POST /v1/swarm-pass`) with the account's own session, and signed by the
// key in the node's vault, which nobody else has.
//   node tracker.mjs <port> <root host name> <the scratch CA's certificate (pem)> <pass giver> <swarm_pass tool> <played host> <file with its secret (hex)>
// `pass giver`: the program of PsiTube's live walk (client-plugin/tests/live.rs,
// `a_pass_for_a_walk`), which needs the environment that walk wrote down
// (LIVE_*: the chain, the accounts whose key roots are published, two blocks
// of an owner that a signed-in account may read).
// A SECOND HOST, PLAYED: `played host` is an account of the scratch chain's
// registry whose key is a test's own (no node runs it; its secret is the
// file given), so that what only a host's signature can show is walked too:
// a pass of ANOTHER host of the registry, a host's pass for another
// network, and the two clocks' tolerance at its edges. `swarm_pass tool`
// signs those. The host whose door is asked is never signed for here.
// THE PLAYED HOST'S SECRET IS A TEST'S, ON A SCRATCH CHAIN ONLY: the file is
// made by the runner in its own scratch folder, is never in this tree, and
// no package or shipped data names that account or its key.
// OVER TLS ONLY (wss): a node answers no plain HTTP on a TCP port. The
// node is reached at 127.0.0.1 with the service's name as the TLS server
// name and in `Host`, so that no name needs resolving; its certificate is
// checked against the scratch CA given, which is in no keychain.
import crypto from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { execFileSync } from "node:child_process";

const [port, root, caFile, giver, tool, played, playedFile] = process.argv.slice(2);
const viewers = (process.env.LIVE_VIEWERS ?? "").split(" ").filter(Boolean);
const videos = { v1: process.env.LIVE_MANIFEST, v2: process.env.LIVE_OTHER_BLOCK };
if (!port || !root || !caFile || !giver || !tool || !played || !playedFile || viewers.length < 5 || !videos.v1 || !videos.v2) {
    console.error("usage: node tracker.mjs <port> <root host name> <the scratch CA's certificate (pem)> <pass giver> <swarm_pass tool> <played host> <file with its secret (hex)>   (with the live walk's LIVE_* environment: five viewers, two blocks)");
    process.exit(2);
}
const [alice, bob, carol, dave, erin] = viewers;
const ca = fs.readFileSync(caFile);
/** How a service of the node is reached: TLS to 127.0.0.1 under the service's own name. */
const at = (service) => ({ host: "127.0.0.1", port, ca, servername: `${service}.${root}` });
let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const hex = (bytes) => Buffer.from(bytes).toString("hex");
/** The network's id, as any service of the node answers it (`/common/chainid`). */
const chainId = await new Promise((resolve, reject) =>
    https
        .get({ ...at("transact"), path: "/common/chainid", headers: { Host: `transact.${root}` } }, (reply) => {
            let text = "";
            reply.on("data", (part) => (text += part)).on("end", () => resolve(JSON.parse(text).toLowerCase()));
        })
        .on("error", reject),
);
/** What the host's door answers `account` for the block: the giver's line, `PASS <pass>` or `REFUSED <words>`. */
const asked = (video, account) => {
    const said = execFileSync(giver, ["a_pass_for_a_walk", "--exact", "--nocapture"], { encoding: "utf8", env: { ...process.env, LIVE_VIEWER: account, PSITUBE_PASS: videos[video] } });
    return /^(PASS|REFUSED) .*$/m.exec(said)?.[0] ?? `NOTHING ${said.slice(0, 200)}`;
};
/** A real pass: the host's, for `account` and the video's block. */
const pass = ({ video, account = alice }) => {
    const said = asked(video, account);
    if (!said.startsWith("PASS ")) throw new Error(`no pass for ${account}: ${said}`);
    return said.slice(5).trim();
};
const playedSecret = fs.readFileSync(playedFile, "utf8").trim();
/** A pass SIGNED HERE, by the played host's key unless another is given: whatever is said of host, time and network. */
const signed = ({ video, account, host = played, key = playedSecret, life = 20000, id = hex(crypto.randomBytes(16)), chain = chainId }) =>
    execFileSync(tool, ["pass", key, host, videos[video], account, String(Date.now() + life), id, chain], { encoding: "utf8" }).trim();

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

// A ROOM'S KEPT COUNT THAT IS WRONG PUTS ITSELF RIGHT (LIVE_PART; run by the runner's heal note, which first has a
// FAULTY service on the node make the count wrong, then the true one installed with no restart of the node).
if (process.env.LIVE_PART === "drift") {
    // On the faulty service ("stopped" leaves the count): two join, one says stopped, the other's socket closes.
    const drift = (peer_id, more = {}) => announce(peer_id, [], { info_hash: "DRIFT", ...more });
    const one = await open(`?pass=${signed({ video: "v2", account: "drifta" })}`);
    const two = await open(`?pass=${signed({ video: "v2", account: "driftb" })}`);
    one.say(drift("D1"));
    two.say(drift("D2"));
    await until("both answered", () => one.got.length === 1 && two.got.length === 1);
    one.say(drift("D1", { event: "stopped" }));
    // (No announce after it: an announce is what puts a count right. The count is now 2 with one peer in the
    // room; when the other socket closes it is 1 with nobody.)
    await sleep(500);
    one.end();
    two.end();
    await sleep(1500);
    console.log("drift: two joined, one said stopped to the faulty service, both sockets closed");
    process.exit(0);
}
if (process.env.LIVE_PART === "healed") {
    const drift = (peer_id) => announce(peer_id, [], { info_hash: "DRIFT" });
    const first = await open(`?pass=${signed({ video: "v2", account: "healc" })}`);
    first.say(drift("H1"));
    await until("H1 answered", () => first.got.length === 1);
    check(first.got[0]?.incomplete === 1, `a room whose kept count was left at 1 with nobody in it: the next announce there is told 1, itself (${first.got[0]?.incomplete}); the count was put right with no restart`);
    const second = await open(`?pass=${signed({ video: "v2", account: "heald" })}`);
    second.say(drift("H2"));
    await until("H2 answered", () => second.got.length === 1);
    check(second.got[0]?.incomplete === 2, `and it stays right: the next one is told 2 (${second.got[0]?.incomplete})`);
    console.log(bad ? `\n${bad} failed` : "\nall passed");
    process.exit(bad ? 1 : 0);
}

// 1. Who is let in.
const kept = pass({ video: "v1", account: erin }); // for the end: a real pass, never used, past its time
const keptAt = Date.now();
check((await open("")).status === 403, "no pass: refused (403)");
check((await open("?pass=00")).status === 403, "what is no pass: refused");
check((await open(`?pass=${signed({ video: "v1", account: alice, host: "hosta", key: hex(crypto.randomBytes(32)) })}`)).status === 403, "a pass for this network, this video and now, signed by a key the chain does not have: refused");
check((await open(`?pass=${signed({ video: "v1", account: alice, host: "hosta" })}`)).status === 403, "a pass naming the host, signed by ANOTHER host's key: refused");
check((await open(`?pass=${signed({ video: "v1", account: alice, host: "prod" })}`)).status === 403, "a pass naming an account that is no host with a key: refused");
check((await open(`?pass=${signed({ video: "v1", account: "pa" })}`)).status === 101, "a pass of another host of the registry, signed by its own key: admitted (each host's passes are checked against that host's key)");
check((await open(`?pass=${signed({ video: "v1", account: "pb", chain: hex(crypto.randomBytes(32)) })}`)).status === 403, "a pass a host signed for another network: refused");
// THE HOST'S CLOCK AND THIS NODE'S MAY DIFFER BY 30 s EACH WAY: a pass whose host is that far behind or ahead admits;
// past that, either way, it does not.
check((await open(`?pass=${signed({ video: "v1", account: "pb", life: -40000 })}`)).status === 403, "a pass that ended 40 s ago: refused");
check((await open(`?pass=${signed({ video: "v1", account: "pb", life: 120000 })}`)).status === 403, "a pass good for longer than a pass may be: refused");
const behind = signed({ video: "v2", account: "skewa", life: -20000 });
check((await open(`?pass=${behind}`)).status === 101, "a pass whose host's clock is 20 s behind this node's (ended 20 s ago by ours): admitted");
check((await open(`?pass=${signed({ video: "v2", account: "skewb", life: 50000 })}`)).status === 101, "a pass whose host's clock is 20 s ahead (good for 50 s by ours): admitted");
// A used pass is remembered past its own end, for as long as the tolerance still admits it.
check((await open(`?pass=${behind}`)).status === 403, "that pass a second time, after its own end: refused (remembered for the tolerance too)");
const real = pass({ video: "v1" });
check(real.includes(videos.v1) && !real.includes(videos.v2), "the host's pass names the video's block (its hex is the pass's pssz)");
check((await open(`?pass=${real.replace(videos.v1, videos.v2)}`)).status === 403, "the host's pass with another video's id put in its place: refused");
const a = await open(`?pass=${real}`);
check(a.status === 101 && typeof a.say === "function", "the host's pass, as the door gave it: admitted (101)");
check((await open(`?pass=${real}`)).status === 403, "the same pass a second time: refused (one pass, one socket)");
check(asked("v1", process.env.LIVE_STRANGER).startsWith("REFUSED "), "an account with no key roots on chain gets no session at the host, so no pass");

// 2. Two viewers of one video: an offer goes over, the answer comes back, to those two and nobody else.
const b = await open(`?pass=${pass({ video: "v1", account: bob })}`);
const c = await open(`?pass=${pass({ video: "v2", account: carol })}`); // ANOTHER video, the same room name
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
const d = await open(`?pass=${pass({ video: "v1", account: dave })}`);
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
for (let n = 0; n < 4; n++) many.push(await open(`?pass=${pass({ video: n % 2 ? "v2" : "v1", account: erin })}`));
check(many.every((end) => end.status === 101), "four sockets of one account: admitted");
check((await open(`?pass=${pass({ video: "v1", account: erin })}`)).status === 429, "a fifth: refused (429)");
many[0].end();
await sleep(500);
check((await open(`?pass=${pass({ video: "v1", account: erin })}`)).status === 101, "after one closed, the next is admitted");

// 7. The allowance: a burst of 20, then messages are dropped until it fills again.
// (carol's one socket was closed above.)
const f = await open(`?pass=${pass({ video: "v2", account: carol })}`);
for (let n = 0; n < 40; n++) f.say(announce("F"));
await sleep(1500);
check(f.got.length >= 20 && f.got.length <= 26 && !f.closed, `40 announces at once: ${f.got.length} answered (the burst of 20 and what two a second added), the rest dropped`);

// 8. A REAL PASS PAST ITS TIME: good for 30 s by the host's clock, and the two clocks may differ by 30 s; after that, never.
many[1].end();
await sleep(Math.max(0, keptAt + 62000 - Date.now()));
check((await open(`?pass=${kept}`)).status === 403, `a pass the host gave ${Math.round((Date.now() - keptAt) / 1000)} s ago, never used: refused`);
const fresh = await open(`?pass=${pass({ video: "v1", account: erin })}`);
check(fresh.status === 101, "and a new one for the same account and video: admitted");

// 9. A SOCKET THAT GOES SILENT (nothing said for two announce intervals, 120 s) is closed and leaves its room when
//    somebody else arrives or speaks; one that announced in time stays. (Passes of the played host: any account.)
const hush = (peer_id, offers = []) => announce(peer_id, offers, { info_hash: "HUSH" });
const quiet = await open(`?pass=${signed({ video: "v2", account: "quiet" })}`);
const keeps = await open(`?pass=${signed({ video: "v2", account: "keeps" })}`);
const mute = await open(`?pass=${signed({ video: "v2", account: "mute" })}`); // admitted, and never says a word
quiet.say(hush("Q"));
await until("Q's announce answered", () => quiet.got.length === 1);
const quietAt = Date.now();
keeps.say(hush("K"));
await until("K's announce answered", () => keeps.got.length === 1);
check(keeps.got[0]?.incomplete === 2, "two in the room: the one that will go silent and the one that will not");
await sleep(70000);
keeps.say(hush("K"));
await until("K's second announce answered", () => keeps.got.length === 2);
check(keeps.got[1]?.incomplete === 2 && !quiet.closed && !mute.closed, `70 s of silence is not silence yet: both are in the room (${keeps.got[1]?.incomplete}) and no socket was closed`);
await sleep(Math.max(0, quietAt + 125000 - Date.now()));
const late = await open(`?pass=${signed({ video: "v2", account: "late" })}`);
late.say(hush("L", ["o9"]));
await until("L's announce answered", () => late.got.length === 1);
await until("the silent sockets closed", () => quiet.closed && mute.closed, 8000);
check(quiet.closed && mute.closed, `after ${Math.round((Date.now() - quietAt) / 1000)} s with nothing said, when somebody else arrived: the silent socket and the one that never spoke were closed (${quiet.closed}, ${mute.closed})`);
check(late.got[0]?.incomplete === 2, `and the silent one left its room: the newcomer was told two, itself and the one that kept announcing (${late.got[0]?.incomplete})`);
await until("L's offer at K", () => keeps.got.some((m) => m.offer_id === "o9"), 3000);
check(keeps.got.some((m) => m.offer_id === "o9") && !quiet.got.some((m) => m.offer_id === "o9") && !keeps.closed, "the newcomer's offer went to the one that kept announcing, which was not closed, and not to the silent one");

// 10. A ROOM IS BOUNDED, by the node operator's setting (`max_peers`; 2,000 where none is set). THE RUNNER SET IT TO 3
//     on the node's own socket before this walk (LIVE_SOCKET), and puts the default back after.
const http = await import("node:http");
const operator = (method, body) =>
    new Promise((resolve, reject) => {
        const request = http.request({ socketPath: process.env.LIVE_SOCKET, path: "/config", method, headers: { Host: `x-swarm.${root}`, ...(body ? { "Content-Type": "application/json" } : {}) } }, (reply) => {
            let text = "";
            reply.on("data", (part) => (text += part)).on("end", () => resolve({ status: reply.statusCode, text }));
        });
        request.on("error", reject);
        request.end(body);
    });
const overTls = (method, body) =>
    new Promise((resolve, reject) => {
        const request = https.request({ ...at("x-swarm"), path: "/config", method, headers: { Host: `x-swarm.${root}`, ...(body ? { "Content-Type": "application/json" } : {}) } }, (reply) => (reply.resume(), resolve(reply.statusCode)));
        request.on("error", reject);
        request.end(body);
    });
const setting = await operator("GET");
check(setting.status === 200 && JSON.parse(setting.text).max_peers === 3 && JSON.parse(setting.text).default === 2000, `the operator's door, on the node's socket, says the bound in force: ${setting.text}`);
check((await overTls("POST", '{"max_peers":50}')) === 403 && (await overTls("GET")) === 403 && JSON.parse((await operator("GET")).text).max_peers === 3, "over TCP the door answers nobody (403), and what was posted there changed nothing");
check((await operator("POST", '{"max_peers":100001}')).status === 400 && JSON.parse((await operator("GET")).text).max_peers === 3, "a bound larger than a bound may be: refused, and nothing changed");
const full = (peer_id, offers = [], more = {}) => announce(peer_id, offers, { info_hash: "FULL", ...more });
const inside = [];
for (const n of [1, 2, 3]) {
    const end = await open(`?pass=${signed({ video: "v2", account: `in${n}` })}`);
    end.say(full(`P${n}`));
    await until(`P${n}'s announce answered`, () => end.got.length === 1);
    inside.push(end);
}
check(inside.map((end) => end.got[0]?.incomplete).join() === "1,2,3", `three peers fill a room of three (${inside.map((end) => end.got[0]?.incomplete)})`);
const fourth = await open(`?pass=${signed({ video: "v2", account: "in4" })}`);
check(fourth.status === 101, "a fourth viewer is admitted to the tracker (its pass is good)");
fourth.say(full("P4", ["o10"]));
await sleep(2500);
check(fourth.got.length === 0 && !inside.some((end) => end.got.some((m) => m.offer_id === "o10")), `but NOT TAKEN INTO THE FULL ROOM: its announce is not answered (${fourth.got.length}) and its offer is handed to nobody`);
inside[0].say(full("P1", ["o11"]));
await until("P1's second announce answered", () => inside[0].got.filter((m) => m.interval).length === 2);
await until("P1's offer at another inside", () => inside.slice(1).some((end) => end.got.some((m) => m.offer_id === "o11")), 3000);
check(inside[0].got.filter((m) => m.interval)[1]?.incomplete === 3 && inside.slice(1).some((end) => end.got.some((m) => m.offer_id === "o11")) && !fourth.got.some((m) => m.offer_id === "o11"), "the three inside keep their places: one announces again, is told three, and its offer goes to another of them (not to the fourth)");
inside[1].say(full("P2", [], { event: "stopped" }));
await sleep(400);
fourth.say(full("P4", ["o12"]));
await until("P4's announce answered", () => fourth.got.length === 1);
check(fourth.got[0]?.incomplete === 3, `when one of them leaves, the fourth is taken at its next announce (${fourth.got[0]?.incomplete})`);

console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
