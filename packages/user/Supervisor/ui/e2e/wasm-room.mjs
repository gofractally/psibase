// ROOM FOR A WASM MEMORY, IN A REAL ENGINE (src/host/room.ts; gofractally/psibase#3153). No node, no port: the page,
// the worker's script and room.ts itself (its types stripped) are answered by the browser's own request
// interception at a made-up https origin.
//
// WHAT THE MEND STANDS ON, and what this checks with the tree's own room.ts running in a page and in a worker:
//   - one tab holds a bounded number of Wasm memories over every context it runs; a memory nothing references
//     counts until the context that made it is collected; a making that is refused collects ONLY ITS OWN context;
//   - so a worker's start is refused while the tab is full of what the PAGE dropped, and stays refused;
//   - the engine says so with an error of a KIND (`refusedForRoom`), and
//   - ONE memory of no page made by the page (`makeOneMemory`) makes the worker's start go (`startWithRoom`), in
//     one round, or in two where somebody else let a memory go in between; and where the tab is full of memories
//     that ARE in use, the worker is told the engine's refusal after `ROOM_ROUNDS` askings and no more.
// An engine that has no such ceiling (none was met in Playwright's WebKit with 4000 memories) has nothing to mend:
// that is said, and nothing is asserted there. A browser release may change any of this: run it again then.
//
// Nothing here waits by the clock, and no worker is ended while its memories are counted: every state is reached
// by makings that are refused or go, so each step's figures are the same in every run.
//
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [WALK_BROWSER=webkit] [CHROME=<binary>]
//   [CAP=<the most memories tried: 400>] node wasm-room.mjs
//
// (Playwright's WebKit is not Safari. Every step prints PASS or FAIL; the exit code is 1 if any failed.)
import fs from "node:fs";
import { createRequire, stripTypeScriptTypes } from "node:module";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const CAP = Number(process.env.CAP ?? 400);
const ORIGIN = "https://wasm-room.test";
const ROOM = stripTypeScriptTypes(fs.readFileSync(path.join(here, "../src/host/room.ts"), "utf8"));
// (A shared worker's own imports are not answered by the interception: its script carries room.ts in itself.)
const ROOM_IN_A_SCRIPT = ROOM.replace(/^export /gm, "");

// A module of one memory and nothing else: what a start has to be given by the engine.
const BYTES = "[0, 97, 115, 109, 1, 0, 0, 0, 5, 3, 1, 0, 1, 7, 5, 1, 1, 109, 2, 0]";
const KIND = `const kind = (e) => ({ name: e && e.name, room: refusedForRoom(e), message: String(e && e.message).slice(0, 120) });`;
// THE WORKER: its start is `startWithRoom` around one instantiation; room is asked of the page, as a host asks its frames.
const WORKER = `
${ROOM_IN_A_SCRIPT}
${KIND}
const compiled = WebAssembly.compile(new Uint8Array(${BYTES}));
let kept = [];
let post;
let waiting = new Map();
let last = 0;
const makeRoom = () => new Promise((resolve) => { const n = ++last; waiting.set(n, resolve); post({ t: "make-room", n }); });
const hear = async (m) => {
    if (m.t === "room-made") return void waiting.get(m.n)?.();
    if (m.t === "drop") return post({ t: "done", id: m.id, dropped: kept.splice(0).length });
    // "start": \`count\` starts, each one instantiation, kept; with room asked for where it is refused, or without.
    // \`asked\`: the askings in all; \`most\`: the most for ONE start.
    const module = await compiled;
    let asked = 0;
    let most = 0;
    const got = [];
    let failure = null;
    for (let i = 0; i < m.count && !failure; i++) {
        let mine = 0;
        try {
            got.push(await startWithRoom(() => WebAssembly.instantiate(module, {}), m.room ? () => (mine++, makeRoom()) : undefined));
        } catch (e) {
            failure = kind(e);
        }
        asked += mine;
        most = Math.max(most, mine);
    }
    kept.push(...got);
    post({ t: "done", id: m.id, started: got.length, asked, most, failure, rounds: ROOM_ROUNDS });
};
if ("onconnect" in self) self.onconnect = (event) => { const port = event.ports[0]; post = (m) => port.postMessage(m); port.onmessage = (e) => void hear(e.data); post({ t: "ready" }); };
else { post = (m) => self.postMessage(m); self.onmessage = (e) => void hear(e.data); post({ t: "ready" }); }
`;
// THE PAGE: makes room when a worker of its asks, with the tree's own `makeOneMemory`.
const PAGE = `<!doctype html><meta charset="utf-8"><title>wasm room</title><body><script type="module">
import { makeOneMemory, refusedForRoom } from "/room.js";
${KIND}
const workers = {};
let last = 0;
const ask = (name, message) => new Promise((resolve) => { const id = ++last; workers[name].asks.set(id, resolve); workers[name].post({ ...message, id }); });
window.room = {
    made: 0,
    kept: [],
    first: null,
    firstGave: null,
    /** Up to \`count\` memories of one page, kept or dropped at once. */
    memories(count, keep) {
        const got = [];
        let failure = null;
        for (let i = 0; i < count && !failure; i++) {
            try { got.push(new WebAssembly.Memory({ initial: 1 })); } catch (e) { failure = kind(e); }
        }
        if (keep) window.room.kept.push(...got);
        return { made: got.length, failure };
    },
    async instantiate() {
        try { await WebAssembly.instantiate(await WebAssembly.compile(new Uint8Array(${BYTES})), {}); return null; } catch (e) { return kind(e); }
    },
    drop: () => window.room.kept.splice(0).length,
    worker(name, shared) {
        return new Promise((resolve) => {
            const w = shared ? new SharedWorker("/worker.js", name) : new Worker("/worker.js");
            const port = shared ? w.port : w;
            const entry = (workers[name] = { post: (m) => port.postMessage(m), asks: new Map() });
            w.onerror = (e) => resolve("refused: " + String(e.message || e.type));
            port.onmessage = (e) => {
                const m = e.data;
                if (m.t === "ready") return resolve("made");
                if (m.t === "done") return void entry.asks.get(m.id)?.(m);
                if (m.t !== "make-room") return;
                // (What a frame does when its host asks it for room: remote.ts. \`first\`: what somebody else does
                // between the worker's refusal and this page's making, once.)
                void (async () => {
                    const first = window.room.first;
                    window.room.first = null;
                    if (first) window.room.firstGave = await first();
                    makeOneMemory();
                    window.room.made++;
                    entry.post({ t: "room-made", n: m.n });
                })();
            };
            if (shared) port.start();
        });
    },
    ask,
    /** Before this page's next making for a worker, the worker \`name\` lets go what it holds and takes ONE again:
     *  refused at the ceiling, its own context is collected for it, so one memory fewer is counted afterwards. */
    letGoFirst(name) {
        window.room.first = async () => {
            const dropped = (await ask(name, { t: "drop" })).dropped;
            return { dropped, took: (await ask(name, { t: "start", count: 1, room: false })).started };
        };
    },
};
window.ready = true;
</script></body>`;

const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = ENGINE === "webkit" ? await pw.webkit.launch({ headless: true }) : await pw.chromium.launch({ executablePath: exe, headless: true });

let failed = 0;
const say = (ok, line) => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"}  ${line}`);
};
const j = (v) => JSON.stringify(v);

console.log(`${ENGINE} ${browser.version()}; at most ${CAP} memories tried`);
// Each kind of worker in a tab of its own (a browser context of its own: nothing of the other's is counted in it).
for (const shared of [false, true]) {
    const name = shared ? "shared" : "dedicated";
    const context = await browser.newContext();
    await context.route(`${ORIGIN}/**`, (route) => {
        const { pathname } = new URL(route.request().url());
        if (pathname === "/room.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: ROOM });
        if (pathname === "/worker.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: WORKER });
        return route.fulfill({ status: 200, contentType: "text/html", body: PAGE });
    });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e).slice(0, 200)));
    await page.goto(`${ORIGIN}/`);
    await page.waitForFunction(() => window.ready === true, null, { timeout: 15000 });
    const inPage = (fn, ...args) => page.evaluate(([fn, args]) => window.room[fn](...args), [fn, args]);
    const ask = (who, message) =>
        Promise.race([page.evaluate(([who, message]) => window.room.ask(who, message), [who, message]), new Promise((done) => setTimeout(() => done({ noAnswer: true }), 30000))]);
    const roomsMade = () => page.evaluate(() => window.room.made);

    // 1. THE CEILING
    const full = await inPage("memories", CAP, true);
    if (!full.failure) {
        const more = (await inPage("worker", "plain", false)) === "made" ? await ask("plain", { t: "start", count: CAP, room: false }) : { started: 0 };
        console.log(`NO CEILING MET: the page keeps ${full.made} memories and a worker of its ${more.started} more, and nothing was refused. This engine has nothing to mend here; nothing is asserted.`);
        await browser.close();
        process.exit(0);
    }
    const N = full.made;
    console.log(`---- a ${name} worker`);
    say(N > 0 && full.failure.room === true, `1. the tab holds ${N} memories and no more; the engine refuses the next with ${j(full.failure)}`);
    const own = await inPage("instantiate");
    say(own?.room === true, `1. a START is refused the same way, by its kind: ${j(own)}`);
    await inPage("drop");

    const made = await inPage("worker", name, shared);
    const other = await inPage("worker", "other", false);
    if (made !== "made" || other !== "made") {
        console.log(`(a ${name} worker: ${made}; another beside it: ${other}. Not checked in this engine.)`);
        await context.close();
        continue;
    }
    // 2. FULL OF WHAT THE PAGE DROPPED
    await inPage("memories", CAP, false);
    const refused = await ask(name, { t: "start", count: 1, room: false });
    const again = await ask(name, { t: "start", count: 1, room: false });
    say(refused.started === 0 && refused.failure?.room === true && again.started === 0 && again.failure?.room === true,
        `2. the tab full of memories the PAGE dropped: the worker's start is refused, and again (its own context has nothing to collect): ${j(refused.failure)}`);
    // 3. THE PAGE MAKES ROOM
    let before = await roomsMade();
    const went = await ask(name, { t: "start", count: 1, room: true });
    say(went.started === 1 && went.asked === 1 && (await roomsMade()) === before + 1,
        `3. the same start with room asked for: the page made ONE memory of no page, and the start went (${j({ started: went.started, asked: went.asked, failure: went.failure })})`);
    // (The other worker takes two; the page fills what is left, which says how much room came back, and drops it.)
    const holds = await ask("other", { t: "start", count: 2, room: false });
    const back = await inPage("memories", CAP, false);
    say(holds.started === 2 && back.made === N - 3,
        `3. and ALL the tab's room is back, the page keeping nothing of its making: beside the worker's one and another worker's two the page makes ${back.made} more before it is refused (of ${N}; all is ${N - 3})`);
    // 4. A MEMORY LET GO IN BETWEEN: the page's first making passes with nothing collected, and takes the room
    await inPage("letGoFirst", "other");
    before = await roomsMade();
    const second = await ask(name, { t: "start", count: 1, room: true });
    const gave = await page.evaluate(() => window.room.firstGave);
    say(second.started === 1 && second.most === second.rounds && second.rounds === 2 && gave?.dropped === 2 && gave?.took === 1 && (await roomsMade()) === before + 2,
        `4. the tab full again; between the worker's refusal and the page's making another worker let one go (${j(gave)}): the first making collects nothing, the start is refused again, and goes after the second (${j({ started: second.started, asked: second.asked, failure: second.failure })}; the bound: ${second.rounds})`);
    // 5. FULL OF MEMORIES THAT ARE IN USE
    await inPage("memories", CAP, true);
    before = await roomsMade();
    const none = await ask(name, { t: "start", count: 1, room: true });
    say(none.started === 0 && none.failure?.room === true && none.asked === none.rounds && (await roomsMade()) === before + none.rounds,
        `5. the tab full of memories the page KEEPS: room is asked for ${none.asked} times (the bound: ${none.rounds}), nothing can be made, and the worker is told the engine's refusal: ${j(none.failure)}`);
    // 6. THE NEXT ASK STARTS ANEW
    await inPage("drop");
    const anew = await ask(name, { t: "start", count: 1, room: true });
    say(anew.started === 1 && anew.asked === 1, `6. the page lets them go; the next start is a new one: room is asked for once, and it goes (${j({ started: anew.started, asked: anew.asked, failure: anew.failure })})`);
    say(errors.length === 0, `the page had no error of its own: ${j(errors)}`);
    await context.close();
}
console.log(failed ? `${failed} FAILED` : "all held");
await browser.close();
process.exit(failed ? 1 : 0);
