// THE PROOF, on one machine, with stand-ins (DESIGN.md, section 9).
//   PLAYWRIGHT_CORE=<a directory holding playwright-core> node run.mjs <clip cut by ffmpeg> <directory for blocks>
// Headless "Chrome for Testing" from Playwright's cache (CHROME names
// another), a profile of its own that Playwright makes and removes, and
// EVERY ADDRESS BUT 127.0.0.1 REFUSED: by the browser's resolver and by a
// rule on every request, which also writes down anything that tried.
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { cut } from "./cut.mjs";
import { hostKeys } from "./lib/pass.mjs";
import { startServer } from "./server.mjs";
import { startTracker } from "./tracker.mjs";

const [clip, blocks] = process.argv.slice(2);
if (!clip || !blocks || !process.env.PLAYWRIGHT_CORE) {
    console.error("usage: PLAYWRIGHT_CORE=<directory of playwright-core> node run.mjs <clip cut by ffmpeg> <directory for blocks>");
    process.exit(2);
}
const { chromium } = await import(pathToFileURL(path.join(process.env.PLAYWRIGHT_CORE, "index.mjs")).href);
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

const results = [];
const check = (ok, what) => {
    results.push({ ok: !!ok, what });
    console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
};
const mb = (n) => `${(n / 1e6).toFixed(2)} MB`;

const { manifest, cid: manifestId } = await cut(clip, blocks, { codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360 });
const named = manifest.named;
const segmentIds = manifest.segments.map((s) => s.cid);
const videoBytes = manifest.segments.reduce((n, s) => n + s.bytes, 0);
console.log(`the clip: ${segmentIds.length} segments, ${mb(videoBytes)}, the largest ${Math.max(...manifest.segments.map((s) => s.bytes))} bytes; manifest ${manifestId}`);

const host = await hostKeys();
const tracker = await startTracker(host.publicKey);
const server = await startServer({ blocks, hostKey: host.privateKey, tracker: tracker.address });

const browser = await chromium.launch({
    executablePath: exe,
    headless: true,
    args: [
        "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
        "--autoplay-policy=no-user-gesture-required",
        // Candidates as addresses of this machine, not .local names (which the rule above would not resolve).
        "--disable-features=WebRtcHideLocalIpsWithMdns",
    ],
});
const refused = [];
const opened = [];

/** One viewer: its own browser context (own storage, own connections), named in its User-Agent. */
const viewer = async (name, { sharing, urgent = 4, ahead = 30, lying = false }) => {
    const context = await browser.newContext({ userAgent: `psitube-proof/${name}` });
    await context.route("**/*", (route) => {
        const url = new URL(route.request().url());
        if (url.hostname === "127.0.0.1" || url.protocol === "blob:" || url.protocol === "data:") return route.continue();
        refused.push({ name, url: url.href });
        return route.abort();
    });
    // What the page constructs, counted before any of its code runs.
    await context.addInitScript(() => {
        const made = (window.made = { sockets: [], peer_connections: 0, ice_servers: [], candidates: [] });
        const Socket = window.WebSocket;
        window.WebSocket = new Proxy(Socket, { construct: (target, args) => (made.sockets.push(String(args[0]).split("?")[0]), new target(...args)) });
        const Peer = window.RTCPeerConnection;
        window.RTCPeerConnection = new Proxy(Peer, {
            construct: (target, args) => {
                made.peer_connections++;
                made.ice_servers.push(...(args[0]?.iceServers ?? []));
                const connection = new target(...args);
                connection.addEventListener("icecandidate", (event) => event.candidate && made.candidates.push(event.candidate.candidate));
                return connection;
            },
        });
    });
    const page = await context.newPage();
    page.on("websocket", (socket) => opened.push({ name, url: socket.url().split("?")[0] }));
    page.on("pageerror", (error) => console.log(`  [${name}] page error: ${error.message}`));
    await page.goto(`${server.origin}/?manifest=${manifestId}&sharing=${sharing ? 1 : 0}&urgent=${urgent}&ahead=${ahead}${lying ? "&lying=1" : ""}`);
    const read = () => page.evaluate(() => ({ ...window.stats, made: window.made }));
    const until = async (what, done, seconds = 120) => {
        const end = Date.now() + seconds * 1000;
        for (;;) {
            const stats = await read();
            if (stats.state === "failed") throw new Error(`${name}: ${stats.fault}`);
            if (done(stats)) return stats;
            if (Date.now() > end) throw new Error(`${name}: waited ${seconds} s for ${what}; ${JSON.stringify({ ...stats, segments: stats.segments.length })}`);
            await new Promise((r) => setTimeout(r, 250));
        }
    };
    return { name, read, until, close: () => context.close() };
};
const whole = (s) => s.duration > 0 && s.buffered >= s.duration - 0.25;
const fromHost = (name) => server.log.filter((l) => l.door === "host: read" && l.who === name);
// The media: the library's byte events count segments, not the manifest and the init block.
const hostBytes = (name) => fromHost(name).filter((l) => segmentIds.includes(l.cid)).reduce((n, l) => n + l.bytes, 0);
const line = (name, s) => `${name.toUpperCase().padEnd(5)} sharing ${s.sharing ? "ON " : "OFF"}  host ${mb(s.host_bytes).padStart(8)} (server's log: ${mb(hostBytes(name))})  peers ${mb(s.peer_bytes).padStart(8)}  sent ${mb(s.sent_bytes).padStart(8)}  segments by peer ${s.segments.filter((x) => x.source === "p2p").length}/${s.segments.length}`;

/** Whether the tracker lets a socket in at `address`. */
const admitted = (address) =>
    new Promise((done) => {
        const socket = new WebSocket(address);
        socket.onopen = () => (socket.close(), done(true));
        socket.onerror = () => done(false);
    });

let failed = null;
try {
    console.log("\n0. The tracker admits a socket on a pass, once, and on nothing else");
    const probe = await (await fetch(`${server.origin}/pass?manifest=${manifestId}`, { headers: { "User-Agent": "psitube-proof/probe" } })).json();
    const other = await hostKeys();
    const { signPass } = await import("./lib/pass.mjs");
    const forged = await signPass(other.privateKey, { id: "f", manifest: manifestId, account: "mallory", charged: "mallory", expires_ms: Date.now() + 20000 });
    check(!(await admitted(tracker.address)), "no pass: refused");
    check(!(await admitted(`${tracker.address}?pass=${encodeURIComponent(forged)}`)), "a pass another key signed: refused");
    check(await admitted(`${tracker.address}?pass=${encodeURIComponent(probe.pass)}`), "the host's pass: admitted");
    check(!(await admitted(`${tracker.address}?pass=${encodeURIComponent(probe.pass)}`)), "the same pass a second time: refused (one pass, one socket)");
    tracker.log.admitted.length = 0;

    console.log("\n1. A (sharing on) alone takes the whole video from the host");
    const a = await viewer("a", { sharing: true, ahead: 120 });
    const a1 = await a.until("the whole video", whole);
    check(a1.peer_bytes === 0 && a1.segments.every((s) => s.source === "http"), "A, alone in the swarm, took every segment from the host");
    check(named.every((cid) => fromHost("a").some((l) => l.cid === cid)), "the host's log has every block of the video for A");

    console.log("\n2. B (sharing on) and C (sharing off) play the same video");
    const b = await viewer("b", { sharing: true });
    const c = await viewer("c", { sharing: false, ahead: 120 });
    const c1 = await c.until("the whole video", whole);
    const b1 = await b.until("the whole video", (s) => whole(s) && s.time > 4);
    const a2 = await a.read();

    const byPeer = b1.segments.filter((s) => s.source === "p2p").map((s) => s.cid);
    check(byPeer.length >= 1, `B took ${byPeer.length} of ${b1.segments.length} segments from a peer over WebRTC (the library's own onSegmentLoaded)`);
    check(byPeer.length > 0 && byPeer.every((cid) => !fromHost("b").some((l) => l.cid === cid)), "the host's log has NO request by B for any segment B took from a peer");
    check(b1.peer_bytes > 0 && a2.sent_bytes > 0, `the bytes: B received ${mb(b1.peer_bytes)} from peers, A sent ${mb(a2.sent_bytes)}`);
    // A segment a peer began and the host finished: the page asks the host for the WHOLE block (so that its own
    // check covers every byte the host sent), and the library counts as "host" only the part it still needed.
    const mixed = b1.peer_passed.filter((cid) => !byPeer.includes(cid));
    const sizeOf = new Map(manifest.segments.map((s) => [s.cid, s.bytes]));
    const lost = mixed.reduce((n, cid) => n + sizeOf.get(cid), 0) - (hostBytes("b") - b1.host_bytes);
    check(hostBytes("b") >= b1.host_bytes && lost >= 0 && (mixed.length > 0 || hostBytes("b") === b1.host_bytes), `the host's own count for B is ${hostBytes("b")} bytes; the library counts ${b1.host_bytes} as from the host${mixed.length ? ` (${mixed.length} segment(s) a peer began and the host finished: the host sent those whole)` : " (the same)"}`);
    check(b1.host_bytes + b1.peer_bytes === videoBytes, `host + peers for B is the video's segments exactly: ${b1.host_bytes + b1.peer_bytes} of ${videoBytes} bytes`);
    const hostChecked = new Set(fromHost("b").map((l) => l.cid));
    check(b1.host_refused === 0 && b1.errors.length === 0 && b1.peer_refused.length === 0 && fromHost("b").length === b1.host_checked && b1.segments.every((s) => (s.source === "p2p" ? b1.peer_passed.includes(s.cid) : hostChecked.has(s.cid))),
        `every block B played was checked against its content id first: ${b1.peer_passed.length} checks of peers' bytes, ${b1.host_checked} of the host's (every request in the host's log: the manifest, the init block, segments), none refused`);
    check(b1.time > 4 && b1.fault === null, `B plays (at ${b1.time.toFixed(1)} s of ${b1.duration.toFixed(1)} s)`);
    check(b1.made.sockets.length >= 1 && b1.made.sockets.every((u) => u === `${tracker.address}/` || u === tracker.address), "B's only socket is the tracker's");
    check([a2, b1].every((s) => s.made.ice_servers.length === 0), "no ICE server was given to any peer connection (no STUN, no TURN)");

    check(c1.made.sockets.length === 0 && c1.made.peer_connections === 0 && c1.made.candidates.length === 0, `C (sharing off) opened NO socket and made NO peer connection: no ICE at all (${JSON.stringify(c1.made)})`);
    check(!fromHost("c").some((l) => l.door === "host: pass") && !server.log.some((l) => l.door === "host: pass" && l.who === "c"), "C asked for no swarm pass");
    check(c1.peer_bytes === 0 && c1.sent_bytes === 0 && c1.segments.length === segmentIds.length && c1.segments.every((s) => s.source === "http") && c1.host_refused === 0, "C took every segment from the host and gave nothing");
    check(named.every((cid) => fromHost("c").some((l) => l.cid === cid)) && c1.host_bytes === hostBytes("c"), `the host's log has every block for C; C's count (${c1.host_bytes}) is the host's (${hostBytes("c")})`);
    check(tracker.log.admitted.length === 2 && tracker.log.admitted.every((p) => p.account !== "c" && p.manifest === manifestId), `the tracker admitted exactly A and B, each on a pass naming its account and this video: ${JSON.stringify(tracker.log.admitted.map((p) => p.account))}`);

    console.log(`\n   ${line("a", a2)}\n   ${line("b", b1)}\n   ${line("c", c1)}`);
    console.log(`   B took from a peer the segments numbered ${byPeer.map((cid) => segmentIds.indexOf(cid)).join(" ")}`);
    console.log(`   B's candidates: ${[...new Set(b1.made.candidates.map((x) => x.split(" ").slice(4, 8).join(" ")))].join(" | ")}`);
    console.log(`   the tracker carried ${JSON.stringify(tracker.state.said)} and no other kind of message`);
    await Promise.all([a.close(), b.close(), c.close()]);

    console.log("\n3. A peer that gives WRONG bytes: L holds three corrupted segments; V has sharing on");
    const wrong = new Set(segmentIds.slice(20, 23));
    server.corrupt.who = "liar";
    server.corrupt.cids = wrong;
    const l = await viewer("liar", { sharing: true, ahead: 120, lying: true });
    await l.until("the whole video, wrong bytes and all", (s) => s.segments.length >= segmentIds.length, 120).catch(async (e) => {
        // L's own player may choke on what it was given; what matters is what it holds.
        console.log(`   (L: ${e.message.slice(0, 160)})`);
    });
    check(fromHost("liar").filter((x) => x.lied).length === wrong.size, "the stand-in host gave L three segments of wrong bytes (the right length), which L did not check");
    const v = await viewer("v", { sharing: true });
    const v1 = await v.until("the whole video", (s) => whole(s) && s.time > 4);
    check(v1.peer_refused.length >= 1 && v1.peer_refused.every((cid) => wrong.has(cid)), `the id check refused ${v1.peer_refused.length} segment(s) L sent, each one of the corrupted, and passed ${v1.peer_checked - v1.peer_refused.length} true ones`);
    check(v1.peer_errors.includes("validation-failed") && v1.peers_closed >= 1, `the library closed the peer for it (its own onPeerError: ${JSON.stringify(v1.peer_errors)}; ${v1.peers_connected} connected, ${v1.peers_closed} closed)`);
    const loaded = new Map(v1.segments.map((s) => [s.cid, s.source]));
    check([...wrong].every((cid) => loaded.get(cid) === "http" && fromHost("v").some((x) => x.cid === cid && !x.lied)), "all three corrupted segments reached V's player from the HOST, with the right bytes");
    check(segmentIds.every((cid) => loaded.has(cid)) && v1.host_refused === 0 && v1.fault === null, "V has the whole video and nothing unchecked; playback went on");
    const v2 = await v.until("playing past the corrupted part's first request", (s) => s.time > v1.time + 2, 30);
    check(v2.time > v1.time + 2, `V still plays (at ${v2.time.toFixed(1)} s)`);
    console.log(`\n   ${line("v", v2)}\n   V's segment errors: ${JSON.stringify(v2.errors.map((e) => ({ segment: segmentIds.indexOf(e.cid), type: e.type, source: e.source })))}; refused segments numbered ${v2.peer_refused.map((cid) => segmentIds.indexOf(cid)).join(" ")}`);
    await Promise.all([l.close(), v.close()]);

    console.log("\n4. A HOST that gives wrong bytes to pages that check (the page's own check of the host, sharing off and on)");
    const hostWrong = new Set(segmentIds.slice(1, 3));
    server.corrupt.cids = hostWrong;
    for (const [name, sharing] of [["h", false], ["hs", true]]) {
        server.corrupt.who = name;
        const h = await viewer(name, { sharing });
        // (Not `until`: the player giving up on a block it cannot have is the right end here.)
        let h1 = await h.read();
        for (const end = Date.now() + 60000; Date.now() < end && !(h1.host_refused >= 1 && (h1.state === "failed" || h1.host_refused >= 4)); h1 = await h.read()) await new Promise((r) => setTimeout(r, 250));
        const lied = fromHost(name).filter((x) => x.lied);
        check(lied.length >= 1 && h1.host_refused === lied.length, `${name} (sharing ${sharing ? "on" : "off"}): the host sent wrong bytes ${lied.length} time(s) and the page refused every one (${h1.host_refused})`);
        check(!h1.segments.some((x) => hostWrong.has(x.cid)) && h1.buffered < 6.5, `${name}: no wrong block reached the player (it holds ${h1.buffered.toFixed(1)} s, up to the first wrong block, and ${h1.segments.length} segments, none of them one of the two)`);
        await h.close();
    }

    check(refused.length === 0, `no page asked for any address but 127.0.0.1 (${refused.length} refused${refused.length ? `: ${JSON.stringify(refused)}` : ""})`);
    check(opened.every((o) => o.url.startsWith(tracker.address)), `every websocket the browser opened was to the tracker (${opened.length})`);
} catch (error) {
    failed = error;
    console.log(`FAIL ${error.message}`);
}
await browser.close();
await server.close();
await tracker.close();
const bad = results.filter((r) => !r.ok).length + (failed ? 1 : 0);
console.log(`\n${results.length - results.filter((r) => !r.ok).length} passed, ${bad} failed`);
process.exit(bad ? 1 : 0);
