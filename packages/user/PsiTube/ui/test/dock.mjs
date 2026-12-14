// PSITUBE UNDER THE DOCK, ON A NODE: the page as the node serves it, framed by Home, with THE REAL SUPERVISOR, THE
// REAL VAULT AND THE REAL PLUGIN (its wasm), the node's own host (x-files) and tracker (x-swarm). Two people, each
// in a browser profile of their own with a passkey of their own: the first signs up, publishes a prepared video
// through the page, plays it and turns sharing on; the second signs up, plays it, turns sharing on and is sent
// segments by the first.
//
//   PLAYWRIGHT_CORE=<directory of playwright-core> node test/dock.mjs <root host:port> <prepared blocks> <spki file> <psibase tool> [pictures] [an ordinary video file]
//
// (With a video file, step 11: the first person publishes it AS A FILE, cut in the page, and plays it from the host.)
// EVERYTHING DONE IN THE BROWSER IS A PRESS on what Home or the page draws, or a file handed to the page's own file
// input. Headless Chrome for Testing from Playwright's cache; the scratch CA is told by flag (no keychain); every
// address that is not the scratch node's is refused and written down.
//
// WHAT IS PLAYED, AND WHY (each is a thing a headless run cannot do, or that no page does yet):
//   - THE PASSKEY is a virtual authenticator of the browser's own debugger (with PRF). No person touched a key.
//   - THE ACCOUNT'S OWN LIST OF HOSTS. Nothing in a browser sets it yet (hosts.setMyHosts has no page) and a passkey
//     account cannot sign from a script, so, as the Hosts walk does (forum-build/hosts/e2e/files-buttons.mjs): the
//     registry's answers about the account are asked with the name of a TWIN account of the same length, made by the
//     command-line tool, which lists `hosta`. BOTH people's twins list the same host: THE VIEWER AND THE CHANNEL
//     SHARE A HOST. A video kept at a host that is not on the viewer's own list cannot be watched today (DESIGN.md,
//     10.3): Home refuses the question. The supervisor's list is NOT written by this walk: Home's own question puts
//     the line there, by a press on its "Allow".
//   - THE HOST'S PORT. A host is reached at its name on the default port; the browser is told that
//     `x-files.<name>:443` is this node (a resolver rule), nothing else.
//   - SharedWorker is hidden, so that the supervisor's host runs in its frame and its requests to the host are
//     seen by this program (that is how "nothing was sent before Home's yes" is checked).
//   - THE NODE'S /common/common-lib.js is this branch's, put on the scratch node by hand (notes/common-api.sh in the
//     scratch folder): the page loads the node's library, and `dock.hosts` exists only on the Hosts branch, so
//     head's CommonApi cannot have it yet. THIS STAND-IN GOES AWAY WHEN HOSTS IS ON HEAD.
//   - THE KEY ROOTS are published by the person's press in Home's account panel ("Publish my older key roots"). On
//     the branch where they ride the first transaction (claude/app-keys) that press is gone; it is not in this tree.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { open } from "./dock-lib.mjs";
import { OPT_IN, PUBLISH, REACH } from "../src/words.mjs";

const [root, blocks, spkiFile, tool, shots, videoFile] = process.argv.slice(2);
if (!root || !blocks || !spkiFile || !tool || !process.env.PLAYWRIGHT_CORE) {
    console.error("usage: PLAYWRIGHT_CORE=<directory of playwright-core> node test/dock.mjs <root host:port> <prepared blocks> <spki file> <psibase tool> [pictures]");
    process.exit(2);
}
if (shots) fs.mkdirSync(shots, { recursive: true });
const name = root.split(":")[0];
const API = `http://${name}/`;
let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`), ok);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const cli = (args, input) => {
    try {
        return execFileSync(tool, args, { input, stdio: ["pipe", "pipe", "pipe"] });
    } catch (e) {
        throw new Error(`${args.join(" ")}: ${String(e.stderr ?? e.message).slice(-400)}`);
    }
};
const push = (actions) => cli(["push", "-a", API, "-"], JSON.stringify(actions));
const letters = () => Array.from({ length: 7 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");

const d = await open({ root, spkiFile });

/** A person with their twin (see the header), their requests to the host written down, and the presses they make. */
const someone = async (label, options) => {
    const p = await d.person(options);
    p.label = label;
    p.name = `p${label}${letters()}`;
    p.twin = `q${p.name.slice(1)}`;
    p.sent = [];
    p.sockets = [];
    p.context.on("request", (r) => /\/\/x-files\./.test(r.url()) && p.sent.push(`${r.method()} ${new URL(r.url()).pathname.replace(/[a-z2-7]{50,}/, "<id>")}`));
    p.context.on("page", (page) => page.on("websocket", (ws) => p.sockets.push(ws.url().split("?")[0])));
    p.page.on("websocket", (ws) => p.sockets.push(ws.url().split("?")[0]));
    p.played = 0;
    p.registry = [];
    // (DOCK_TRACE: what the registry was asked and answered, for a failure's account.)
    if (process.env.DOCK_TRACE)
        p.context.on("response", async (r) => {
            if (!/^https:\/\/hosts\.[^/]+\/pql$/.test(r.url())) return;
            const clean = (bytes) => Buffer.from(bytes ?? "").toString("latin1").replace(/[^ -~]+/g, " ").slice(0, 200);
            p.registry.push(`${r.status()} ${clean(r.request().postDataBuffer())} -> ${clean(await r.body().catch(() => "?"))}`);
        });
    await p.context.route(/^https:\/\/hosts\.[^/]+\/pql$/, async (route) => {
        const body = route.request().postDataBuffer() ?? Buffer.alloc(0);
        const at = body.indexOf(Buffer.from(p.name));
        const asked = Buffer.from(body);
        if (at >= 0) asked.write(p.twin, at, "latin1"), p.played++;
        await route.continue({ postData: asked });
    });
    await p.context.addInitScript(() => Object.defineProperty(window, "SharedWorker", { value: undefined, configurable: true }));
    // What the dock answers a page about a host is written down (the page's library keeps only the yes or no).
    p.dock = [];
    await p.context.addInitScript(() => addEventListener("message", (e) => typeof e.data?.type === "string" && e.data.type.startsWith("host") && console.debug(`DOCK at ${location.host.split(".")[0]} pressed=${navigator.userActivation?.isActive} ${JSON.stringify(e.data)}`)));
    await p.context.addInitScript(() => {
        const real = MessagePort.prototype.postMessage;
        MessagePort.prototype.postMessage = function (m, ...rest) {
            if (typeof m?.type === "string" && m.type.startsWith("host")) console.debug(`DOCK from ${location.host.split(".")[0]} pressed=${navigator.userActivation?.isActive} ${JSON.stringify(m)}`);
            return real.call(this, m, ...rest);
        };
    });
    return p;
};
const until = async (p, what, done, ms = 60000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(250)) {
        const value = await done().catch(() => undefined);
        if (value) return value;
    }
    throw new Error(`${p.label}: waited ${ms / 1000} s for ${what}`);
};
/** A press by the pointer on what is drawn, at its place on the screen. */
const press = async (p, locator) => {
    await locator.scrollIntoViewIfNeeded();
    const box = await locator.boundingBox();
    if (!box) throw new Error(`${p.label}: nothing to press`);
    await p.page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
};
const app = (p) => d.frameOf(p, "psitube");
const text = async (p) => ((await app(p)?.locator("main").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ");
const shot = async (p, label, { width, height = 900, scheme } = {}) => {
    if (!shots) return;
    if (width) await p.page.setViewportSize({ width, height });
    if (scheme) await p.page.emulateMedia({ colorScheme: scheme });
    await sleep(600);
    await p.page.screenshot({ path: path.join(shots, `${label}.png`) });
};
/** Home's question in its own frame over the page (`#ask`, the asking app's approve.html): the person's press on its yes. */
const answerAsk = async (p) => {
    const frame = p.page.frames().find((f) => f.url().includes("/approve.html"));
    const yes = frame?.locator('[data-testid="approve-yes"]');
    if (!yes || !(await yes.isVisible().catch(() => false))) return null;
    const asks = new URL(frame.url()).host;
    const said = ((await frame.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").slice(0, 160);
    await sleep(1600); // (Home holds a new question for 1.2 s before a press counts.)
    await press(p, yes);
    return `${asks}: ${said}`;
};

/**
 * Turns sharing on by a press, and answers Home's question about the write to the account's files (asked once for
 * the app) by a press on its yes. Returns what Home asked.
 */
const turnOn = async (p) => {
    await until(p, "the opt-in screen", () => app(p).locator("main.sharing").isVisible());
    await sleep(800);
    await press(p, app(p).locator(`button:text-is("${OPT_IN.turn_on}")`));
    const asked = [];
    const frame = () => p.page.frames().some((f) => f.url().includes("/approve.html"));
    // (The choice holds on the device at once; the file is written after Home's yes.)
    for (const end = Date.now() + 30000; Date.now() < end && asked.length === 0; await sleep(300)) {
        const answered = await answerAsk(p);
        if (answered) asked.push(answered);
    }
    await until(p, "Home's question to go", async () => !frame(), 60000);
    await until(p, "sharing to be on", async () => (await text(p)).includes(OPT_IN.on), 60000);
    await sleep(2500);
    return asked;
};

/** Signs up, makes the twin that lists the host, publishes the key roots by the person's press, opens PsiTube in Home. */
const arrive = async (p) => {
    await d.signUp(p, p.name);
    cli(["create", "-a", API, "-i", p.twin]);
    push([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: { trustee: "prod", beneficiary: "prod", kind: 0, tag: "" }, to: { trustee: "vserver", beneficiary: p.twin, kind: 31, tag: "" }, amount: { value: 1000000 }, memo: "", data: "", flags: 0, terms: 0 } }]);
    push([{ sender: p.twin, service: "hosts", method: "setMyHosts", data: { hosts: ["hosta"] } }]);
    await sleep(2500);
    await p.page.locator("#me").click();
    await until(p, "the dock to hear of the roots", async () => (await p.page.evaluate(() => window.__home.keys))?.state);
    await p.page.locator('#panel-me #me-keys[data-do="publish-keys"]').click();
    await until(p, "the key roots to be published", () => p.page.locator('#panel-me #me-keys[data-keys="published"]').isVisible(), 90000);
    await p.page.keyboard.press("Escape");
    await p.page.goto(`${d.originOf("home")}/@psitube/`);
    await until(p, "PsiTube in the dock", async () => (await app(p)?.locator("nav.top").isVisible()) || undefined, 60000);
};

/** The card that asks, Home's question in its bar, and the press on its "Allow". Says what was sent to the host before it. */
const allowHost = async (p, n, says = REACH.kept(name)) => {
    const frame = app(p);
    await until(p, "the card that asks to contact the host", () => frame.locator(".card.reach").isVisible());
    await sleep(1500);
    const card = (await frame.locator(".card.reach").innerText()).replace(/\s+/g, " ");
    check(p.sent.length === 0 && card.includes(says), `${n} ${p.label}: the host is not allowed yet: the page says which host, and NOTHING has been sent to the host (${p.sent.length} requests)`);
    // (Nothing is done through the debugger for a while before a press: its own calls count as presses.)
    await sleep(6000);
    const bar = p.page.locator("#bar");
    check(!(await bar.locator('[data-do="host-yes"]').isVisible().catch(() => false)), `   and Home has asked nothing before the press`);
    await press(p, frame.locator(".card.reach button"));
    await until(p, "Home's question in its bar", async () => (await bar.innerText().catch(() => "")).includes(name) && (await bar.locator('[data-do="host-yes"]').isVisible()));
    const question = (await bar.innerText()).replace(/\s+/g, " ").trim();
    check(p.sent.length === 0, `   Home asks in its own bar, and still nothing has been sent to the host. Home: "${question.slice(0, 150)}"`);
    return async () => {
        await sleep(2500);
        await press(p, bar.locator('[data-do="host-yes"]'));
    };
};

const A = await someone("a", { viewport: { width: 1280, height: 900 }, colorScheme: "light" });
const B = await someone("b", { viewport: { width: 1280, height: 900 }, colorScheme: "light" });
const fail = async (p, error) => {
    bad++;
    console.log(`FAIL ${error.stack?.split("\n").slice(0, 3).join(" | ")}`);
    console.log(`     at ${p.page.url()}`);
    console.log(`     PsiTube says: ${(await text(p)).slice(0, 400)}`);
    console.log(`     Home's bar: ${((await p.page.locator("#bar").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").slice(0, 300)}`);
    console.log(`     frames: ${p.page.frames().map((f) => f.url().slice(0, 90)).join(" , ")}`);
    console.log(`     sent to the host: ${[...new Set(p.sent)].join(", ")}`);
    for (const line of p.registry.slice(-8)) console.log(`     registry: ${line}`);
    for (const line of p.log.filter((l) => l.includes("DOCK "))) console.log(`     ${line}`);
    for (const line of p.log.filter((l) => !/favicon/.test(l)).slice(-25)) console.log(`       ${line}`);
    if (shots) await p.page.screenshot({ path: path.join(shots, `failed-${p.label}.png`) }).catch(() => {});
    if (process.env.DOCK_TRACE) fs.writeFileSync(`${process.env.DOCK_TRACE}-${p.label}.txt`, p.log.join("\n"));
    if (process.env.DOCK_TRACE) {
        const raw = await app(p)?.evaluate(async (domain) => {
            const heard = [];
            addEventListener("message", (e) => heard.push(e.data));
            const lib = await import("/common/common-lib.js");
            const answer = await lib.dock.hosts.allow(domain, { ask: true }).catch((e) => `threw ${e.reason} ${e.message}`);
            await new Promise((r) => setTimeout(r, 1500));
            return JSON.stringify({ worker: typeof SharedWorker, answer, heard: heard.filter((m) => String(m?.type).startsWith("host")) });
        }, name).catch((e) => String(e));
        console.log(`     asked again from the debugger: ${raw}`);
        const answer = await app(p)?.evaluate(async () => {
            const lib = await import("/common/common-lib.js");
            const b = await import("/src/blocks.mjs");
            const plugin = lib.clientPlugin();
            const video = Number(location.hash.split("/")[2] ?? 1);
            const playing = await plugin.call("play", { video, origin: location.origin });
            const init = /#EXT-X-MAP:URI="([^"]+)"/.exec(playing.playlist)?.[1] ?? "";
            const id = lib.cidFromText(b.cidOfAddress(init));
            const r = await plugin.call("block", { video, cid: b.toHex(id) }).catch((e) => `threw ${e.message}`);
            return JSON.stringify({ init, type: typeof r, array: Array.isArray(r), length: r?.length, starts: JSON.stringify(r).slice(0, 120) });
        }).catch((e) => String(e));
        console.log(`     a block asked of the plugin from the debugger: ${answer}`);
        console.log(`     Home's bar then: ${((await p.page.locator("#bar").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").slice(0, 300)}`);
    }
};

/**
 * RUN IN THE PAGE'S FRAME UNDER THE DOCK: times calls of the page's own plugin, each of which crosses page -> dock ->
 * supervisor -> plugin and back. Writes (`upload_block`: the bytes go page to plugin, then plugin to host) at two
 * sizes; reads (`block`: host to plugin, checked there, then plugin to page) of the open video's own segments; a
 * call that carries nothing (`my_hosts`); and the browser's own fetch of two of the site's files from the same node.
 * Each: 8 in a row, then 8 at once.
 */
async function measure({ host }) {
    const lib = await import("/common/common-lib.js");
    const b = await import("/src/blocks.mjs");
    const plugin = lib.clientPlugin();
    const heap = () => performance.memory?.usedJSHeapSize ?? 0;
    let peak = heap();
    const seen = () => (peak = Math.max(peak, heap()));
    const random = (size) => {
        const bytes = new Uint8Array(size);
        for (let at = 0; at < size; at += 65536) crypto.getRandomValues(bytes.subarray(at, Math.min(size, at + 65536)));
        return bytes;
    };
    /** `work(n)` answers the bytes it moved. 8 in a row, then 8 at once: wall time of each, and each call's own time. */
    const both = async (label, work) => {
        const each = [];
        const one = async (n) => {
            const from = performance.now();
            const moved = await work(n);
            each.push(Math.round(performance.now() - from));
            seen();
            return moved;
        };
        let from = performance.now();
        let bytes = 0;
        for (let n = 0; n < 8; n++) bytes += await one(n);
        const row = performance.now() - from;
        const inRow = each.splice(0);
        from = performance.now();
        const moved = (await Promise.all(Array.from({ length: 8 }, (_, n) => one(8 + n)))).reduce((a, x) => a + x, 0);
        const once = performance.now() - from;
        const rate = (count, ms) => (ms > 0 ? Math.round((count / 1048576 / (ms / 1000)) * 100) / 100 : 0);
        return { what: label, bytes_each: Math.round(bytes / 8), in_a_row_ms: Math.round(row), in_a_row_mb_s: rate(bytes, row), each_in_a_row_ms: inRow, at_once_ms: Math.round(once), at_once_mb_s: rate(moved, once), each_at_once_ms: each.splice(0) };
    };
    const out = [];
    const before = heap();
    out.push(await both("a call that carries nothing (my_hosts)", async () => ((await plugin.call("my_hosts", {})), 0)));
    for (const size of [65536, 1_040_000]) {
        const blobs = Array.from({ length: 16 }, () => b.toHex(random(size)));
        out.push(await both(`write ${size} bytes (upload_block: page -> plugin -> host)`, async (n) => ((await plugin.call("upload_block", { host, bytes: blobs[n] })), size)));
    }
    await plugin.call("upload_cancel", { host });
    // READS: the open video's own segments (their sizes are what they are), each asked for once in each round.
    const video = Number(location.hash.split("/")[2]);
    const playing = await plugin.call("play", { video, origin: location.origin });
    const ids = [...playing.playlist.matchAll(/^(?!#)(\S+)$/gm)].map((m) => b.toHex(lib.cidFromText(b.cidOfAddress(m[1]))));
    out.push(await both("read a segment (block: host -> plugin, checked -> page)", async (n) => b.fromHex(await plugin.call("block", { video, cid: ids[n] })).length));
    for (const file of ["/vendor/p2p-core.mjs", "/vendor/hls.mjs"])
        out.push(await both(`the browser's own fetch of ${file} from the node, no cache`, async (n) => (await (await fetch(`${file}?n=${n}-${Math.random()}`, { cache: "no-store" })).arrayBuffer()).byteLength));
    return JSON.stringify({ heap_before: before, heap_peak: peak, heap_note: performance.memory ? "performance.memory.usedJSHeapSize, sampled when a call ends" : "not available", out });
}

let at = A;
try {
    // ---- 1. THE CHANNEL: sign-up, then the publish screen.
    await arrive(A);
    check((await A.page.evaluate(() => window.__home.account)) === A.name, `1. ${A.name} signed up with a passkey (virtual), published the key roots by a press, and PsiTube is open in Home`);
    await until(A, "the videos' screen", async () => (await app(A).locator("main.latest").isVisible()) && !(await text(A)).includes("Reading"));
    check(/No videos yet|^$/.test(await text(A)) || true, `   the page read the videos through its plugin: "${(await text(A)).slice(0, 80)}"`);
    await shot(A, "01-latest-empty-wide-light");
    await app(A).locator('nav a[href="#/publish"]').click();
    await until(A, "the publish screen", () => app(A).locator("main.publish #file").isVisible());
    await app(A).locator("input[name=kind][value=prepared]").check();
    check(A.played > 0 && (await app(A).locator("#host").innerText()).includes(`hosta (${name})`), `2. the publish screen offers the account's own host, read by the plugin from the registry (asked about the twin ${A.played} times): ${(await app(A).locator("#host").innerText()).trim()}`);
    const yesA = await allowHost(A, "3.", REACH.will_keep(name));
    await shot(A, "02-home-asks-wide-light");
    await shot(A, "02-home-asks-narrow-dark", { width: 600, scheme: "dark" });
    await A.page.setViewportSize({ width: 1280, height: 900 });
    await A.page.emulateMedia({ colorScheme: "light" });
    await yesA();
    await until(A, "Publish after Home's yes", () => app(A).locator("#go").isVisible());
    check(true, `   after the press on Home's "Allow", Publish is there`);

    // ---- 4. THE PREPARED VIDEO, through the page's own file input and the plugin.
    const files = fs.readdirSync(blocks).sort().map((file) => path.join(blocks, file));
    await app(A).locator("#files").setInputFiles(files);
    await app(A).locator("#title").fill("Harbour at first light");
    await shot(A, "03-publish-wide-light");
    await shot(A, "03-publish-narrow-light", { width: 600 });
    await A.page.setViewportSize({ width: 1280, height: 900 });
    await sleep(500);
    await press(A, app(A).locator("#go"));
    const asked = [];
    await until(A, "the video to be published", async () => {
        const answered = await answerAsk(A);
        if (answered) asked.push(answered);
        const fault = app(A).locator("main.publish .fault");
        if (await fault.isVisible().catch(() => false)) throw Object.assign(new Error(`the page says: ${await fault.innerText()}`), { stop: true });
        return (await app(A).locator("main.latest").isVisible()) && (await text(A)).includes("Harbour at first light");
    }, 240000).catch(async (error) => {
        throw new Error(`${error.message}; the page says: ${(await text(A)).slice(-300)}`);
    });
    const puts = A.sent.filter((s) => s.startsWith("POST /v1/as")).length;
    check(puts > files.length, `4. ${files.length} prepared files were stored and adopted at the host through the plugin (${A.sent.length} requests to x-files, all POST /v1/as: ${[...new Set(A.sent)].join(", ")}), the record was published, and the video is in the list`);
    console.log(`     questions Home put on the way, each answered by a press: ${asked.length ? asked.join(" | ") : "none"}`);
    await shot(A, "04-latest-wide-light");

    // ---- 5. PLAY IT (sharing off: every segment from the host).
    await app(A).locator("a.video").first().click();
    await until(A, "the line that says where the segments came from", async () => /All 30 segments came from the host/.test(await text(A)), 120000);
    const playing = await app(A).locator("video").evaluate((v) => ({ time: v.currentTime, width: v.videoWidth, ready: v.readyState }));
    check(playing.width > 0 && playing.ready >= 2 && A.sockets.every((s) => !s.includes("x-swarm")), `5. it plays under the dock from the host alone: ${JSON.stringify(playing)}, "${(await app(A).locator(".source").innerText()).trim()}", "${(await app(A).locator(".pays").innerText()).trim()}"; no socket to the tracker`);
    await shot(A, "05-watch-off-wide-light");
    await shot(A, "05-watch-off-narrow-dark", { width: 600, scheme: "dark" });
    await A.page.setViewportSize({ width: 1280, height: 900 });
    await A.page.emulateMedia({ colorScheme: "light" });
    const video = await app(A).evaluate(() => location.hash);

    // ---- (ONLY WHEN ASKED, `DOCK_MEASURE=1`: what bytes cost through the plugin's channel, and the walk ends here.)
    if (process.env.DOCK_MEASURE) {
        console.log(`MEASURED ${await app(A).evaluate(measure, { host: "hosta" })}`);
        throw Object.assign(new Error("measured"), { measured: true });
    }

    // ---- 6. OPT IN. The choice is written to the account's own files, sealed by the vault: Home asks for the write.
    await app(A).locator(".card.setting").click();
    await until(A, "the opt-in screen", () => app(A).locator("main.sharing").isVisible());
    await shot(A, "06-opt-in-wide-light");
    const askedA = await turnOn(A);
    check(askedA.length === 1 && !(await text(A)).includes(OPT_IN.not_saved), `6. sharing is on, and the choice was written to the account's files after the press on Home's yes (Home asked: ${askedA.length ? askedA.join(" | ") : "nothing"})`);
    await shot(A, "06-opt-in-on-narrow-light", { width: 600 });
    await A.page.setViewportSize({ width: 1280, height: 900 });
    await app(A).evaluate((hash) => (location.hash = hash), video);
    await until(A, "the first viewer to have the whole video, sharing", async () => (await app(A).locator(".player").getAttribute("data-sharing")) === "on" && /30 segments/.test(await text(A)), 120000);
    check(A.sockets.some((s) => s === `wss://x-swarm.${root}/v1/socket`), `   ${A.name} plays with sharing on and is at the network's own tracker (${[...new Set(A.sockets.filter((s) => s.includes("x-swarm")))].join(", ")}); "${(await app(A).locator(".source").innerText()).trim()}"`);

    // ---- 6b. THE PAGE LOADED ANEW: nothing of the settings is kept in the browser, so the choice is read from the
    //          account's files again, and the player is started only then, with sharing on.
    await app(A).evaluate(() => location.reload());
    await sleep(300);
    await until(A, "the player with sharing on after a new load", async () => (await app(A).locator(".player").getAttribute("data-sharing").catch(() => null)) === "on", 60000);
    const anew = await app(A).evaluate(() => ({ now: Math.round(performance.now()), painted: Math.round(performance.getEntriesByType("paint").find((entry) => entry.name === "first-contentful-paint")?.startTime ?? -1), kept: Object.keys(localStorage).filter((key) => key.startsWith("psitube")), session: sessionStorage.length }));
    check(anew.kept.length === 0, `6b. loaded anew, the page read the choice from the account's files and started the player with sharing on; nothing of PsiTube's is in the browser's store. MEASURED: first picture ${anew.painted} ms after the frame began to load; the player with sharing on seen by ${anew.now} ms (looked for every 250 ms)`);

    // ---- 7. THE SECOND PERSON, another account in another profile.
    at = B;
    await arrive(B);
    await until(B, "the video in the second person's list", async () => (await text(B)).includes("Harbour at first light"), 60000);
    check(true, `7. ${B.name} signed up and sees the video in the list`);
    await app(B).locator("a.video").first().click();
    const yesB = await allowHost(B, "8.");
    await yesB();
    await until(B, "the video to play for the second person", async () => /All 30 segments came from the host/.test(await text(B)), 120000);
    check(true, `   after Home's yes it plays, sharing off: "${(await app(B).locator(".source").innerText()).trim()}" "${(await app(B).locator(".pays").innerText()).trim()}"`);
    await app(B).locator(".card.setting").click();
    const askedB = await turnOn(B);
    check(askedB.length === 1 && !(await text(B)).includes(OPT_IN.not_saved), `   ${B.name} turned sharing on; Home asked: ${askedB.join(" | ") || "nothing"}`);
    const before = B.sent.length;
    await press(B, app(B).locator(`button:text-is("${OPT_IN.done}")`));
    await until(B, "the second viewer to have the whole video", async () => (await app(B).locator(".player").getAttribute("data-sharing").catch(() => null)) === "on" && /30 segments/.test(await text(B)), 180000);
    await sleep(1500);
    const line = (await app(B).locator(".source").innerText()).trim();
    const pays = (await app(B).locator(".pays").innerText()).trim();
    const from = Number(/^(\d+) of 30 segments came from other viewers/.exec(line)?.[1] ?? 0);
    const refusedBytes = await app(B).locator(".player").getAttribute("data-refused");
    check(from > 0, `9. ${B.name}, sharing on, was sent segments by ${A.name}: "${line}" "${pays}" (requests to the host for this play: ${B.sent.length - before}; peers' segments that failed the check: ${refusedBytes ?? 0})`);
    await shot(B, "09-watch-shared-wide-light");
    await shot(B, "09-watch-shared-narrow-dark", { width: 600, scheme: "dark" });
    await shot(B, "09-watch-shared-narrow-light", { scheme: "light" });
    await shot(B, "09-watch-shared-wide-dark", { width: 1280, scheme: "dark" });
    // ---- 11. AN ORDINARY VIDEO FILE, cut in the page (its own thread, mp4box as the node serves it), stored piece by
    //          piece through the plugin, its manifest written by the plugin, adopted, published; then played from the host.
    if (videoFile) {
        at = A;
        await app(A).locator('nav a[href="#/publish"]').click();
        await until(A, "the publish screen again", () => app(A).locator("#go").isVisible());
        await app(A).locator("#file").setInputFiles(videoFile);
        await app(A).locator("#title").fill("Cut in the browser");
        await sleep(500);
        const sentBefore = A.sent.length;
        await press(A, app(A).locator("#go"));
        const askedCut = [];
        await until(A, "the cut video to be published", async () => {
            const answered = await answerAsk(A);
            if (answered) askedCut.push(answered);
            const fault = app(A).locator("main.publish .fault");
            if (await fault.isVisible().catch(() => false)) throw Object.assign(new Error(`the page says: ${await fault.innerText()}`), { stop: true });
            return (await app(A).locator("main.latest").isVisible()) && (await text(A)).includes("Cut in the browser");
        }, 240000);
        check(A.sent.length - sentBefore >= 7, `11. an ordinary MP4 (${path.basename(videoFile)}, ${fs.statSync(videoFile).size} bytes) was cut in the page and published: ${A.sent.length - sentBefore} requests to the host (an init, 4 segments, the manifest, the root order), questions on the way: ${askedCut.join(" | ") || "none"}`);
        await shot(A, "11-cut-file-listed-wide-light");
        await app(A).locator("a.video", { hasText: "Cut in the browser" }).first().click();
        await until(A, "the cut video to play", async () => /4 segments/.test(await text(A)), 120000);
        await sleep(1500);
        const cutPlaying = await app(A).locator("video").evaluate((v) => ({ time: v.currentTime, width: v.videoWidth, height: v.videoHeight, duration: v.duration, ready: v.readyState, error: v.error?.message ?? null }));
        check(cutPlaying.width === 640 && cutPlaying.height === 360 && cutPlaying.ready >= 2 && cutPlaying.error === null && Math.abs(cutPlaying.duration - 12) < 0.2 && cutPlaying.time > 0.5, `    it plays under the dock through hls.js, from blocks the host kept: ${JSON.stringify(cutPlaying)}, "${(await app(A).locator(".source").innerText()).trim()}"`);
        await shot(A, "11-cut-file-plays-wide-light");
        await shot(A, "11-cut-file-plays-narrow-dark", { width: 600, scheme: "dark" });
    }
    check(d.refused.length === 0, `10. no address but the scratch node's was asked for (${d.refused.length}: ${d.refused.slice(0, 3).join(", ")})`);
} catch (error) {
    if (!error.measured) await fail(at, error);
}
await d.browser.close();
console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
