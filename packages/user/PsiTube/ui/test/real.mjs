// THE REAL PAGE IN A BROWSER, FROM A NODE: the site as the node serves it
// (its files, its content policy), the real player and the real sharing
// library, and THE NODE'S OWN TRACKER over wss.
//
//   PLAYWRIGHT_CORE=<directory of playwright-core> node test/real.mjs <root host:port> <blocks> <pass giver> <spki file> [pictures]
//
// WHAT IS REAL: every file of the page (asked of the node at
// `https://psitube.<root>`, with the policy the node sends), hls.js, the
// sharing library, the tracker (`wss://x-swarm.<root>`), WebRTC between
// the pages, the settings helper, the video.
//
// WHAT STANDS IN, and where: `/common/common-lib.js` is answered by this
// test (`common-lib.mjs` beside it: the library's own settings and
// content-id files, and a `clientPlugin` that asks THIS PROGRAM). So the
// plugin, the supervisor and the vault are NOT in this run: the plugin's
// calls are answered here from the fixture's blocks (the plugin itself
// runs against the node in `client-plugin/tests/live.rs`), and the "vault"
// is a reversible scramble of this file. A PASS IS REAL: asked of the
// host's door with a real account's session by `pass giver` (the program
// of that live walk, `a_pass_for_a_walk`, with the LIVE_* environment the
// walk wrote down) and signed by the key in the node's vault. The three
// people who share here are three of that chain's accounts (LIVE_VIEWERS);
// the page knows them by the names below.
//
// Headless Chrome for Testing from Playwright's cache, a profile it makes
// and removes, the scratch CA's certificate told by flag (no keychain),
// and every address but the scratch node's refused and written down.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { stripTypeScriptTypes } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";
import { cidFromText } from "../../proof/lib/cid.mjs";
import { manifestCode } from "../../proof/lib/manifest.mjs";
import { turnOf } from "../src/turn.mjs";
import { OPT_IN, fromHost } from "../src/words.mjs";
import { bar, png } from "./png.mjs";

const [root, blocks, giver, spkiFile, shots] = process.argv.slice(2);
const viewers = (process.env.LIVE_VIEWERS ?? "").split(" ").filter(Boolean);
if (!root || !blocks || !giver || !spkiFile || !process.env.PLAYWRIGHT_CORE || viewers.length < 5) {
    console.error("usage: PLAYWRIGHT_CORE=<directory of playwright-core> node test/real.mjs <root host:port> <blocks> <pass giver> <spki file> [pictures]");
    process.exit(2);
}
if (shots) fs.mkdirSync(shots, { recursive: true });
const here = path.dirname(fileURLToPath(import.meta.url));
const lib = path.join(here, "../../../CommonApi/common/packages/common-lib/src");
const playwright = await import(pathToFileURL(path.join(process.env.PLAYWRIGHT_CORE, "index.mjs")).href);
// BROWSER=firefox or BROWSER=webkit: the same walk, every step, in that browser's build from Playwright's cache
// (the one this playwright-core names; nothing is downloaded). WHAT IS WEAKER THERE: neither has a flag that
// names the one certificate to accept or the one name to resolve, so the scratch node's certificate is accepted
// by "accept any" for these contexts, and other addresses are refused by the route alone.
const kind = process.env.BROWSER ?? "chromium";
if (!["chromium", "firefox", "webkit"].includes(kind)) {
    console.error(`BROWSER is chromium, firefox or webkit, not "${kind}"`);
    process.exit(2);
}
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const origin = `https://psitube.${root}`;
const tracker = `wss://x-swarm.${root}/v1/socket`;
const hex = (bytes) => Buffer.from(bytes).toString("hex");

let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (done, ms = 60000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(200)) if (await done()) return true;
    return false;
};

// ---- the fixture: the manifest among the blocks, opened by PsiTube's own code ----
const code = await manifestCode(fs.readFileSync(path.join(here, "../../proof/dist/manifest.wasm")));
let manifest = null;
let manifestId = null;
for (const name of fs.readdirSync(blocks)) {
    try {
        manifest = code.open(name, new Uint8Array(fs.readFileSync(path.join(blocks, name))));
        manifestId = name;
        break;
    } catch {}
}
if (!manifest) throw new Error("no manifest among the blocks");
const named = new Map(manifest.named.map((cid) => [hex(cidFromText(cid)), cid]));
// (BYTES IN A PLUGIN'S ANSWER ARE HEX IN CAPITALS, as the real library carries them: the walk under the dock found the page reading small letters only.)
const record = { id: 7, owner: "bob", title: "Harbour at first light", manifest: hex(cidFromText(manifestId)).toUpperCase(), thumbnail: "", description: "", hosts: ["hosta"], duration_ms: manifest.segments.reduce((sum, one) => sum + one.duration_ms, 0), width: 640, height: 360, bytes: manifest.segments.reduce((sum, one) => sum + one.bytes, 0), read: 2, published: 2000000000 };
const total = manifest.segments.length;
const seconds = record.duration_ms / 1000;
/** When segment `n` begins, in seconds. */
const begins = (n) => manifest.segments.slice(0, n).reduce((sum, one) => sum + one.duration_ms, 0) / 1000;
/**
 * WHETHER A SEGMENT BEGINS WITH A KEY FRAME: its first fragment is the pictures' (cut.mjs), and each picture's flags
 * are in that fragment's `trun` (a picture that needs another before it has the "not a key frame" bit).
 */
const keyed = (bytes) => {
    const u32 = (at) => bytes.readUInt32BE(at);
    const inside = (from, to, type) => {
        for (let at = from; at + 8 <= to; at += u32(at)) if (bytes.toString("latin1", at + 4, at + 8) === type) return [at + 8, at + u32(at)];
        throw new Error(`no ${type} in a segment`);
    };
    const traf = inside(...inside(0, bytes.length, "moof"), "traf");
    const [at] = inside(...traf, "trun");
    const flags = u32(at) & 0xffffff;
    // (The first picture's flags: said for it alone, or for each picture, or once for all in `tfhd`.)
    let first;
    if (flags & 4) first = u32(at + 8 + (flags & 1 ? 4 : 0));
    else if (flags & 0x400) first = u32(at + 8 + (flags & 1 ? 4 : 0) + (flags & 0x100 ? 4 : 0) + (flags & 0x200 ? 4 : 0));
    else {
        const [head] = inside(...traf, "tfhd");
        const said = u32(head) & 0xffffff;
        if (!(said & 0x20)) throw new Error("a fragment that does not say its pictures' flags");
        first = u32(head + 8 + (said & 1 ? 8 : 0) + (said & 2 ? 4 : 0) + (said & 8 ? 4 : 0) + (said & 0x10 ? 4 : 0));
    }
    return (first & 0x10000) === 0;
};
const keys = manifest.segments.map((one) => keyed(fs.readFileSync(path.join(blocks, one.cid))));

// ---- a pass: the host's own, for one of the chain's accounts and this video's manifest ----
const accounts = { alice: viewers[0], bob: viewers[1], erin: viewers[2], mallory: viewers[3], dave: viewers[4] };
const pass = (name) => {
    const said = execFileSync(giver, ["a_pass_for_a_walk", "--exact", "--nocapture"], { encoding: "utf8", env: { ...process.env, LIVE_VIEWER: accounts[name], PSITUBE_PASS: record.manifest } });
    const given = /^PASS (\S+)$/m.exec(said)?.[1];
    if (!given) throw new Error(`the host gave ${name} (${accounts[name]}) no pass: ${/^REFUSED .*$/m.exec(said)?.[0] ?? said.slice(0, 200)}`);
    return given;
};

// ---- the stand-in for /common/common-lib.js ----
const commonLib = [stripTypeScriptTypes(fs.readFileSync(path.join(lib, "settings.ts"), "utf8")), stripTypeScriptTypes(fs.readFileSync(path.join(lib, "cid.ts"), "utf8")), fs.readFileSync(path.join(here, "common-lib.mjs"), "utf8")].join("\n");

const others = {
    // Play without a press; candidates as addresses of this machine, not .local names.
    firefox: { headless: true, firefoxUserPrefs: { "media.autoplay.default": 0, "media.peerconnection.ice.obfuscate_host_addresses": false } },
    webkit: { headless: true },
};
const browser = kind !== "chromium" ? await playwright[kind].launch(others[kind]) : await playwright.chromium.launch({
    executablePath: exe,
    headless: true,
    args: [
        `--host-resolver-rules=MAP *.${root.split(":")[0]} 127.0.0.1, MAP * ~NOTFOUND`,
        `--ignore-certificate-errors-spki-list=${fs.readFileSync(spkiFile, "utf8").trim()}`,
        "--autoplay-policy=no-user-gesture-required",
        // Candidates as addresses of this machine, not .local names (which the rule above would not resolve).
        "--disable-features=WebRtcHideLocalIpsWithMdns",
    ],
});
console.log(`${kind} ${browser.version()}`);
const refused = [];
let picturing = false;
const picture = async (page, name) => {
    if (!shots) return;
    picturing = true;
    await page.screenshot({ path: path.join(shots, name) });
    await sleep(300);
    picturing = false;
};

/**
 * A person's browser. `lies`: ids (hex) for which the "plugin" answers wrong bytes. `firstPass`: the pass the first
 * ask is answered with (a used one, say).
 */
const person = async (name, { lies = new Set(), firstPass = null, unchecked = false } = {}) => {
    const context = await browser.newContext({ viewport: { width: 900, height: 900 }, ignoreHTTPSErrors: kind !== "chromium" });
    const asked = { calls: [], blocks: [], passes: 0, file: null, sealed: 0, requests: [], sockets: [] };
    await context.route("**/*", (route) => {
        const url = new URL(route.request().url());
        if (url.protocol === "blob:" || url.protocol === "data:") return route.continue();
        if (url.host !== `psitube.${root}`) return refused.push(`${name}: ${url.href}`), route.abort();
        asked.requests.push(url.pathname);
        if (url.pathname === "/common/common-lib.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: commonLib });
        // A LYING PEER'S OWN PAGE (`unchecked`): the page as the node has it but for one line, so that it holds, plays
        // and gives to others whatever its "host" sent. No such page exists outside this test.
        if (unchecked && url.pathname === "/src/blocks.mjs") {
            const honest = fs.readFileSync(path.join(here, "../src/blocks.mjs"), "utf8");
            if (honest.split("    return differ === 0;").length !== 2) throw new Error("blocks.mjs is not as this test knows it");
            return route.fulfill({ status: 200, contentType: "text/javascript", body: honest.replace("    return differ === 0;", "    return true;") });
        }
        return route.continue();
    });
    // What the page would have of a browser, counted before any script of the page runs.
    await context.addInitScript((who) => {
        window.__who = who;
        window.__rtc = 0;
        window.__ws = [];
        window.__opened = [];
        window.__sockets = [];
        const Rtc = window.RTCPeerConnection;
        window.RTCPeerConnection = function (...a) {
            window.__rtc++;
            return new Rtc(...a);
        };
        window.RTCPeerConnection.prototype = Rtc.prototype;
        const Ws = window.WebSocket;
        window.WebSocket = function (url, ...a) {
            window.__ws.push(String(url).split("?")[0]);
            const socket = new Ws(url, ...a);
            socket.addEventListener("open", () => (window.__opened.push(String(url)), window.__sockets.push(socket)));
            return socket;
        };
        window.WebSocket.prototype = Ws.prototype;
        Object.assign(window.WebSocket, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });
        window.__Ws = window.WebSocket;
    }, name);
    const page = await context.newPage();
    page.on("pageerror", (error) => (bad++, console.log(`FAIL ${name}: page error: ${error.message}`)));
    page.on("console", (message) => {
        if (process.env.TALK) console.log(`     ${name} [${message.type()}] ${message.text().slice(0, 300)}`);
        // (Taking a picture, Playwright itself adds a style to the page; WebKit says the policy refused it. That is
        // this walk's doing, not the page's, and only what is said WHILE a picture is taken is left out.)
        if (message.type() === "error" && /Content Security Policy/.test(message.text()) && !picturing) (bad++, console.log(`FAIL ${name}: the policy refused something the page did: ${message.text().slice(0, 200)}`));
    });
    page.on("websocket", (socket) => asked.sockets.push(socket.url().split("?")[0]));
    if (process.env.TALK) page.on("response", (response) => response.status() >= 400 && console.log(`     ${name} ${response.status()} ${response.url()}`));
    // THE PLUGIN'S PART, played here: only what the plugin's own tests show it does.
    await page.exposeFunction("__plugin", async (method, args) => {
        asked.calls.push(method);
        if (process.env.TALK) console.log(`     ${name} plugin.${method}(${JSON.stringify(args).slice(0, 120)})`);
        if (method === "latest") return { videos: [record], next: 0 };
        if (method === "video") return args.id === 7 ? record : null;
        if (method === "where_kept") return args.video === 7 ? [{ account: "hosta", domain: root.split(":")[0] }] : [];
        if (method === "play") return { playlist: manifest.playlist(args.origin), host: "hosta", domain: root.split(":")[0], segments: total, bytes: record.bytes };
        if (method === "block") {
            const cid = named.get(args.cid);
            if (args.video !== 7 || !cid) throw new Error("not a block of this video");
            asked.blocks.push(args.cid);
            const bytes = Buffer.from(fs.readFileSync(path.join(blocks, cid)));
            if (lies.has(args.cid)) bytes[bytes.length - 1] ^= 1;
            return hex(bytes).toUpperCase();
        }
        if (method === "swarm_pass") return asked.passes++ === 0 && firstPass ? firstPass : pass(name);
        if (method === "settings_read") return asked.file;
        if (method === "settings_write") return void (asked.file = args.bytes);
        throw new Error(`no method ${method}`);
    });
    // The "vault": NOT ENCRYPTION, only bytes that are not the document's own, so that a seal left out shows.
    await page.exposeFunction("__seal", (text) => (asked.sealed++, hex(Buffer.from(text, "hex").map((b) => b ^ 0xa7))));
    const open = async (hash = "") => {
        await page.goto(`${origin}/${hash}`);
        await page.waitForSelector("main");
    };
    const text = () => page.evaluate(() => document.querySelector("main")?.innerText ?? "");
    const source = () => page.evaluate(() => document.querySelector(".source:not(.example)")?.textContent ?? "");
    const watch = async () => {
        await page.waitForSelector(".player video");
        await page.evaluate(() => {
            const video = document.querySelector(".player video");
            video.muted = true;
            video.playbackRate = 4;
            video.play().catch(() => {});
        });
    };
    const loaded = async (n) => {
        const ok = await until(async () => new RegExp(`^(All ${n} segments|\\d+ of ${n} segments)`).test(await source()), 90000);
        if (!ok) console.log(`     ${name}: ${(await text()).match(/The video cannot be played[^\n]*/)?.[0] ?? "no fault said"}; ${await source()}`);
        return ok;
    };
    return { name, page, asked, open, text, source, watch, loaded, close: () => context.close() };
};

// ---- 0. the site, as the node sends it ----
const first = await person("carol");
const document = await first.page.goto(`${origin}/`);
const policy = document.headers()["content-security-policy"] ?? "";
check(policy.includes(`connect-src 'self' blob: wss://x-swarm.${root}`) && policy.includes("script-src 'self'") && !policy.includes("unsafe"), `the node sends the page's own policy: its own scripts, and the network's tracker as the one other address it may connect to`);

// ---- 1. SHARING OFF: the host and nobody else ----
await first.open("#/v/7");
await first.watch();
check(await first.loaded(total), `sharing off: the video plays and every segment is counted (${await first.source()})`);
check((await first.source()) === fromHost(total), `the page says so: "${fromHost(total)}"`);
// (A short video is all loaded before it has played a second: the player is given the time.)
await until(() => first.page.evaluate(() => document.querySelector(".player video").currentTime > 1), 20000);
const off = await first.page.evaluate(() => ({ rtc: window.__rtc, ws: window.__ws, time: document.querySelector(".player video").currentTime }));
check(off.time > 1, `the video itself advanced (${off.time.toFixed(1)} s): real frames from blocks the page checked`);
check(off.rtc === 0, `sharing off: NO RTCPeerConnection was made (${off.rtc})`);
check(off.ws.length === 0 && first.asked.sockets.length === 0, `sharing off: NO socket was opened (${JSON.stringify(off.ws)})`);
check(!first.asked.requests.some((file) => /p2p/.test(file)), "sharing off: the sharing library's files were never asked of the node");
check(!first.asked.calls.includes("swarm_pass"), "sharing off: no pass was asked for");
check(first.asked.calls.filter((call) => call === "block").length === total + 1, `each block was asked of the plugin once (${total} segments and the init)`);
await picture(first.page, "real-off.png");

// ---- 1b. A VIDEO WHOSE INIT SAYS "TURN THE PICTURES" (a phone held sideways): upright on the screen, turned by the
//          browser or, where it does not, by the page. (For the fixture that says no turn: nothing is turned.)
{
    const says = turnOf(new Uint8Array(fs.readFileSync(path.join(blocks, manifest.init))));
    const is = await first.page.evaluate(async () => {
        const { browserTurns } = await import("/src/turn.mjs");
        const [screen, video] = [document.querySelector(".player .screen"), document.querySelector(".player video")];
        video.pause();
        video.playbackRate = 1;
        video.currentTime = 2;
        await new Promise((done) => video.addEventListener("seeked", done, { once: true }));
        const had = video.controls;
        video.controls = false;
        screen.querySelector(".controls")?.style.setProperty("visibility", "hidden");
        return { browser: await browserTurns(window), page: screen.dataset.turn ?? null, controls: had, own: screen.querySelector(".controls") !== null };
    });
    if (says === 0) check(is.page === null && is.controls && !is.own, "the video's init says no turn: the page turns nothing and the browser's own controls stand");
    else {
        await sleep(300);
        picturing = true;
        const seen = png(await first.page.locator(".player .screen").screenshot());
        await sleep(300);
        picturing = false;
        // (ffmpeg's test pattern, filmed lying and said to stand: its cyan bar at the top, then magenta, blue, yellow. The picture is 9 by 16 in the box's middle.)
        const wide = (seen.height * 9) / 16 / seen.width;
        const bars = [0.08, 0.3, 0.45, 0.6].map((far) => bar(seen.about(0.5 - 0.35 * wide, far))).join(",");
        check(bars === "cyan,magenta,blue,yellow", `the video's init says a turn of ${says}: THE REAL PLAYER SHOWS IT UPRIGHT (${bars})`);
        check(is.browser ? is.page === null && is.controls && !is.own : is.page === String(says) && !is.controls && is.own, `   turned ${is.browser ? "by this browser; the page leaves it alone" : `by the page (${is.page}), with the page's own controls`}`);
    }
}

// ---- 1c. A PLACE IN THE MIDDLE OF THE VIDEO, asked for before anything of it is had: the picture is there, at that
//          place. Where the video has segments that do NOT begin with a key frame (the cutter's `span`), the place is
//          in the middle of one of those.
{
    const within = keys.map((key, n) => !key && n > total * 0.4).indexOf(true);
    const n = within > 0 ? within : Math.floor(total * 0.6);
    const place = begins(n) + manifest.segments[n].duration_ms / 2000;
    const seeker = await person("frank");
    await seeker.open("#/v/7");
    await seeker.page.waitForSelector(".player video");
    const got = await seeker.page.evaluate(
        ({ place }) =>
            new Promise((done) => {
                const video = document.querySelector(".player video");
                const out = { frame: null, after: null, stalled: 0 };
                const from = performance.now();
                video.muted = true;
                video.addEventListener("waiting", () => out.stalled++);
                const go = () => {
                    video.currentTime = place;
                    // The first picture the browser PRESENTS after the seek, and when.
                    video.addEventListener("seeked", () => video.requestVideoFrameCallback((_now, frame) => ((out.frame = frame.mediaTime), (out.after = Math.round(performance.now() - from)))), { once: true });
                    video.play().catch(() => {});
                };
                if (video.readyState >= 1) go();
                else video.addEventListener("loadedmetadata", go, { once: true });
                setTimeout(() => done({ ...out, time: video.currentTime, buffered: [...Array(video.buffered.length)].map((_, i) => [video.buffered.start(i).toFixed(2), video.buffered.end(i).toFixed(2)].join("-")).join(" ") }), 12000);
            }),
        { place },
    );
    const asked = seeker.asked.blocks.map((cid) => manifest.segments.findIndex((one) => hex(cidFromText(one.cid)) === cid)).filter((i) => i >= 0);
    const what = `segment ${n} of ${total} (${keys[n] ? "begins with a key frame" : "does NOT begin with a key frame"}), ${place.toFixed(2)} s`;
    check(got.frame !== null && Math.abs(got.frame - place) < 0.15, `a place asked for in ${what}: the first picture shown is that place's (${got.frame === null ? "NO PICTURE in 12 s" : `${got.frame.toFixed(2)} s, ${got.after} ms after asking`}); segments asked of the host, in order: ${asked.join(",")}; buffered ${got.buffered}`);
    check(got.time > place + 1, `   and the video plays on from there (at ${got.time.toFixed(2)} s after 12 s; it waited ${got.stalled} times)`);
    await seeker.close();
}

if (process.env.ONLY === "on") {
    const alice = await person("alice");
    await alice.open("#/sharing");
    await alice.page.getByRole("button", { name: OPT_IN.turn_on }).click();
    await alice.open("#/v/7");
    await alice.watch();
    await alice.loaded(total);
    console.log(await alice.text());
    await browser.close();
    process.exit(0);
}
if (process.env.ONLY === "off") (console.log(await first.text(), first.asked.calls.join(" ").slice(0, 300), first.asked.requests.join(" ")), await browser.close(), process.exit(bad ? 1 : 0));
// ---- 2. THE PAGE-SIDE CHECK (bound 2) and the answer to `fetch` (bounds 1, 3, 4), in the page itself ----
const segmentId = manifest.segments[3].cid;
const liar = await person("dave", { lies: new Set([hex(cidFromText(segmentId))]) });
await liar.open("#/");
const door = await liar.page.evaluate(
    async ({ good, bad }) => {
        const { answerBlocks, checkedBlocks, fromHex, toHex, isBlock } = await import("/src/blocks.mjs");
        const block = checkedBlocks(async (cid) => fromHex(await window.__plugin("block", { video: 7, cid: toHex(cid) })));
        const network = [];
        const plain = window.fetch;
        const counting = (input, init) => (network.push(String(input?.url ?? input)), plain(input, init));
        window.fetch = counting;
        const restore = answerBlocks(window, block);
        const out = {};
        const whole = await fetch(`/_block/${good}`);
        const bytes = new Uint8Array(await whole.arrayBuffer());
        out.whole = { status: whole.status, headers: [...whole.headers.keys()].sort().join(","), type: whole.headers.get("content-type"), ok: await isBlock(good, bytes), length: bytes.length };
        const part = await fetch(`/_block/${good}`, { headers: { Range: "bytes=100-199" } });
        const some = new Uint8Array(await part.arrayBuffer());
        out.part = { status: part.status, range: part.headers.get("content-range"), same: some.length === 100 && some.every((b, i) => b === bytes[100 + i]) };
        const lied = await fetch(`/_block/${bad}`);
        out.lied = { status: lied.status, length: (await lied.arrayBuffer()).byteLength };
        out.networkAfterBlocks = network.length;
        // What is NOT a block's name goes to the network untouched.
        const others = [`/_block/${good}?x=1`, `/_block/`, `/_block/${good}/more`, `/src/words.mjs`];
        out.others = [];
        for (const address of others) out.others.push((await fetch(address)).status);
        const post = await fetch(`/_block/${good}`, { method: "POST" });
        out.post = post.status;
        out.network = network.length;
        // Not an address space: an element that names a block gets the node's answer, never the block.
        out.script = await new Promise((done) => {
            const script = document.createElement("script");
            script.src = `/_block/${good}`;
            script.onload = () => done("loaded");
            script.onerror = () => done("error");
            document.head.append(script);
        });
        out.direct = (await plain(`/_block/${good}`)).status;
        out.caches = (await caches.keys()).length;
        out.workers = (await navigator.serviceWorker.getRegistrations()).length;
        restore();
        out.restored = window.fetch === counting ? "plain" : "wrapped";
        out.after = (await fetch(`/_block/${good}`)).status;
        return out;
    },
    { good: manifest.segments[2].cid, bad: segmentId },
);
check(door.whole.status === 200 && door.whole.ok && door.whole.headers === "content-length,content-type" && door.whole.type === "application/octet-stream", `a block's name is answered with the block, as data and with no other header (${door.whole.headers})`);
check(door.part.status === 206 && door.part.range === `bytes 100-199/${door.whole.length}` && door.part.same, "a Range is answered from the whole checked block");
check(door.lied.status === 502 && door.lied.length === 0, "BOUND 2: bytes from the plugin that are not the block: 502 and no bytes");
check(door.networkAfterBlocks === 0, "none of those reached the network");
check(door.network === 5 && door.others.slice(0, 3).every((status) => status === 404) && door.others[3] === 200, `BOUND 1: a query, a bare prefix, a longer path, another file, a POST: each went to the network untouched (${door.others.join(", ")}, POST ${door.post})`);
check(door.script === "error" && door.direct === 404, "BOUND 4: a script element naming a block gets the node's 404, and so does the page's own fetch unwrapped: the name exists only for the caller of the wrapped fetch");
check(door.caches === 0 && door.workers === 0, "BOUND 4: nothing in a cache, no service worker");
check(door.restored === "plain" && door.after === 404, "and when the player stops the page's own fetch is back");

// The lying plugin, sharing off: the player is given no wrong byte and says it cannot play.
await liar.open("#/v/7");
await liar.watch();
// (hls.js asks again a few times before it gives up: the wait is its own.)
const gaveUp = await until(async () => /cannot be played/.test(await liar.text()), 120000);
const reached = await liar.page.evaluate(() => document.querySelector(".player video")?.currentTime ?? 0);
check(gaveUp && reached < begins(4) + 0.5, `a plugin that answers wrong bytes for the fourth segment: the video stops before it (${reached.toFixed(1)} s of ${seconds.toFixed(0)}) and the page says "${(await liar.text()).match(/The video cannot be played[^\n]*/)?.[0] ?? ""}"`);
await liar.close();

// ---- 3. THE SETTING, through the real helper: sealed, in the account's file, read back ----
const alice = await person("alice");
await alice.open("#/sharing");
await alice.page.getByRole("button", { name: OPT_IN.turn_on }).click();
check(await until(async () => alice.asked.file !== null, 10000), "turning sharing on wrote the settings file through the plugin");
const written = Buffer.from(alice.asked.file ?? "", "hex").toString("latin1");
check(alice.asked.sealed > 0 && !written.includes("peer_sharing"), "what was written is what the vault made of it, not the document");
await alice.page.evaluate(() => localStorage.clear());
await alice.open("#/sharing");
check(await until(async () => (await alice.text()).includes(OPT_IN.on), 10000), "with the device's copy gone, the page reads the file and has sharing on");

// ---- 4. SHARING ON: our tracker, and segments from another viewer ----
await alice.open("#/v/7");
await alice.watch();
check(await alice.loaded(total), `alice (sharing on, alone): the whole video, ${await alice.source()}`);
const bob = await person("bob");
await bob.open("#/sharing");
await bob.page.getByRole("button", { name: OPT_IN.turn_on }).click();
await until(async () => bob.asked.file !== null, 10000);
await bob.open("#/v/7");
await bob.watch();
check(await bob.loaded(total), `bob (sharing on, after alice): the whole video, ${await bob.source()}`);
const fromPeers = Number(/^(\d+) of/.exec(await bob.source())?.[1] ?? 0);
check(fromPeers > 0, `bob had ${fromPeers} of ${total} segments from alice, each checked against its id before it was played`);
const pays = await bob.page.evaluate(() => document.querySelector(".pays")?.textContent ?? "");
check(pays.includes(`the ${total - fromPeers} it sent`), `and the page says who pays for the rest: "${pays}"`);
for (const viewer of [alice, bob]) {
    const seen = await viewer.page.evaluate(() => ({ rtc: window.__rtc, ws: [...new Set(window.__ws)] }));
    check(seen.ws.length === 1 && seen.ws[0] === tracker && viewer.asked.sockets.every((url) => url === tracker), `${viewer.name}: the one socket is the network's tracker, over wss (${seen.ws.join(", ")})`);
    check(seen.rtc > 0 && viewer.asked.calls.includes("swarm_pass"), `${viewer.name}: admitted by a pass asked of the plugin (${viewer.asked.passes}), ${seen.rtc} peer connections`);
}
await picture(bob.page, "real-on.png");

// ---- 5. A PASS IS ONE SOCKET: with a pass that was used, the page asks for another and is admitted ----
const used = pass("erin");
// (The socket is admitted and stays open: curl gives up after its 3 seconds, which is its exit 28.)
try {
    execFileSync("curl", ["-s", "-m", "3", "-k", "--http1.1", "--resolve", `x-swarm.${root}:127.0.0.1`, "-H", "Connection: Upgrade", "-H", "Upgrade: websocket", "-H", "Sec-WebSocket-Version: 13", "-H", "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==", "-o", "/dev/null", `https://x-swarm.${root}/v1/socket?pass=${used}`], { encoding: "utf8" });
} catch {}
const erin = await person("erin", { firstPass: used });
await erin.open("#/sharing");
await erin.page.getByRole("button", { name: OPT_IN.turn_on }).click();
await until(async () => erin.asked.file !== null, 10000);
await erin.open("#/v/7");
await erin.watch();
const opened = () => erin.page.evaluate(() => window.__opened.map((url) => decodeURIComponent(url.split("pass=")[1] ?? "")));
check(await until(async () => (await opened()).length >= 1, 30000) && erin.asked.passes === 2, `erin's first pass was refused by the tracker (used): the page asked for another (${erin.asked.passes} asked)`);
check((await opened()).length === 1 && (await opened())[0] !== used, `and the socket that opened is the one with the new pass, not the used one (${(await opened()).length} opened)`);
// An admitted socket that drops: the library would try its address again, with a pass that is now used.
await erin.page.evaluate(() => window.__sockets[0].close());
check(await until(async () => erin.asked.passes >= 3, 30000), `erin's admitted socket dropped: the page asked for a pass again (${erin.asked.passes} asked)`);
check(await erin.loaded(total), `and the video played all the same: ${await erin.source()}`);
await new Promise((done) => setTimeout(done, 8000));
check(erin.asked.passes === 3, `no pass was asked for beyond those (${erin.asked.passes}): a refused pass is not asked for again and again`);
await erin.open("#/");
check(await erin.page.evaluate(() => window.WebSocket === window.__Ws), "and when the player stops the page's own WebSocket is back");

// ---- 6. A LYING PEER: a viewer whose page holds wrong bytes for the later segments and gives them to others ----
for (const gone of [alice, bob, erin]) await gone.close();
const lied = manifest.segments.slice(Math.floor(total * 0.4)).map((segment) => hex(cidFromText(segment.cid ?? segment)));
const mallory = await person("mallory", { lies: new Set(lied), unchecked: true });
await mallory.open("#/sharing");
await mallory.page.getByRole("button", { name: OPT_IN.turn_on }).click();
await until(async () => mallory.asked.file !== null, 10000);
await mallory.open("#/v/7");
await mallory.watch();
check(await mallory.loaded(total), `the lying peer holds the whole video, ${lied.length} of its segments with one byte changed (its own page checks nothing)`);
const dave = await person("dave");
await dave.open("#/sharing");
await dave.page.getByRole("button", { name: OPT_IN.turn_on }).click();
await until(async () => dave.asked.file !== null, 10000);
await dave.open("#/v/7");
await dave.watch();
check(await dave.loaded(total), `dave, beside the lying peer: the whole video, ${await dave.source()}`);
const refusedBytes = Number(await dave.page.evaluate(() => document.querySelector(".player")?.dataset.refused ?? "0"));
check(refusedBytes > 0, `the lying peer's bytes reached dave's page and were thrown away by the check (${refusedBytes} times)`);
const fromHostToo = lied.filter((cid) => dave.asked.blocks.includes(cid)).length;
check(fromHostToo === lied.length, `every segment the peer lied about was asked of the host instead (${fromHostToo} of ${lied.length})`);
const davePeers = Number(/^(\d+) of/.exec(await dave.source())?.[1] ?? 0);
check(davePeers <= total - lied.length, `and none of them is counted as a viewer's (${davePeers} of ${total} from viewers; ${total - lied.length} were true)`);
check(await until(async () => (await dave.page.evaluate(() => document.querySelector(".player video")?.currentTime ?? 0)) > seconds * 0.83, 60000), "dave's video played on through them");

check(refused.length === 0, `nothing but the scratch node was asked for anything (${refused.slice(0, 3).join("; ")})`);
await browser.close();
console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
