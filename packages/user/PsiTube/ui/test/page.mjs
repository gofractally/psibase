// THE PAGE IN A BROWSER, against the dummy hooks: what a person sees and
// what the player is told, in each state. Headless Chrome for Testing from
// Playwright's cache (or BROWSER=firefox, BROWSER=webkit), every address but
// 127.0.0.1 refused.
//   PLAYWRIGHT_CORE=<directory of playwright-core> node test/page.mjs [directory for pictures] [folder of video files]
// (The video files are made by the machine's own ffmpeg where they are not there yet: test/cut-fixtures.mjs.)
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { serve } from "../mock/serve.mjs";
import { CUT, OPT_IN, PLAYER, PUBLISH, REACH, SIGN_IN_TO_BROWSE } from "../src/words.mjs";
import { bar, png } from "./png.mjs";
import { make } from "./cut-fixtures.mjs";

if (!process.env.PLAYWRIGHT_CORE) {
    console.error("usage: PLAYWRIGHT_CORE=<directory of playwright-core> node test/page.mjs [directory for pictures]");
    process.exit(2);
}
const shots = process.argv[2] ?? null;
const mp4 = make(process.argv[3] ?? path.join(os.tmpdir(), "psitube-cut-files"));
if (shots) fs.mkdirSync(shots, { recursive: true });
const playwright = await import(pathToFileURL(path.join(process.env.PLAYWRIGHT_CORE, "index.mjs")).href);
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
// BROWSER=firefox or BROWSER=webkit: the same walk, every step of it, in the build of that browser which this
// playwright-core names and Playwright's cache already holds (nothing is downloaded: a build that is not there
// is an error here). Those two have no flag that refuses other addresses by name; the route below refuses them.
const kind = process.env.BROWSER ?? "chromium";
if (!["chromium", "firefox", "webkit"].includes(kind)) {
    console.error(`BROWSER is chromium, firefox or webkit, not "${kind}"`);
    process.exit(2);
}

let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`));
const server = await serve();
const browser = kind === "chromium" ? await playwright.chromium.launch({ executablePath: exe, headless: true, args: ["--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1"] }) : await playwright[kind].launch({ headless: true });
console.log(`${kind} ${browser.version()}`);
const outside = [];

/** A person's browser: its own storage. `rtc: false`: a browser with no RTCPeerConnection at all. */
const person = async ({ width = 390, height = 800, scheme = "light", rtc = true } = {}) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme });
    // (WebKit puts a worker's reading of the chosen file through here as a blob: address of the page's own.)
    const own = (url) => url.hostname === "127.0.0.1" || (url.protocol === "blob:" && url.pathname.startsWith(`${server.origin}/`));
    await context.route("**/*", (route) => (own(new URL(route.request().url())) ? route.continue() : (outside.push(route.request().url()), route.abort())));
    if (!rtc) await context.addInitScript(() => delete window.RTCPeerConnection);
    const page = await context.newPage();
    page.on("pageerror", (error) => (bad++, console.log(`FAIL page error: ${error.message}`)));
    const open = async (query, hash = "") => {
        await page.goto(`${server.origin}/?${query}${hash}`);
        await page.waitForSelector("main");
    };
    const text = () => page.evaluate(() => document.querySelector("main").innerText);
    // (The player is started once the settings were read from the account's files: a moment after the page.)
    const told = () => page.waitForSelector(".player[data-sharing]", { timeout: 5000 }).then((e) => e.getAttribute("data-sharing"), () => null);
    const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
    const shot = async (name) => shots && (await page.screenshot({ path: path.join(shots, `${name}.png`), fullPage: true }));
    return { page, open, text, told, fits, shot, close: () => context.close() };
};
const line = (p) => p.page.waitForSelector(".source:not([hidden])").then((e) => e.innerText());

try {
    // 1. A signed-in person who never chose: off, and the player is told so.
    const a = await person();
    await a.open("account=alice&instant=1", "#/v/4");
    check((await a.told()) === "off", "nothing chosen: the player is started with sharing OFF");
    check((await line(a)) === "All 30 segments came from the host", "and the line says every segment came from the host");
    check((await a.page.innerText(".pays")) === "You pay the host for what you watch from it.", "who pays is said under the player");
    check((await a.page.innerText(".card.setting")).replace(/\s+/g, " ") === "Share video with other viewers Off", "the setting is shown as Off, and leads to its own screen");
    check(await a.fits(), "390 px wide: nothing runs off the side (watch)");
    await a.shot("watch-off-narrow-light");

    // 2. The setting's own screen: what peers see, said before the button; the example line.
    await a.page.click(".card.setting");
    await a.page.waitForSelector("main.sharing");
    const screen = await a.text();
    check(OPT_IN.seen.every((s) => screen.includes(s)) && screen.includes("your IP address") && screen.includes("what") === true, "the opt-in screen says that viewers see your network address and what you are watching, and what the tracker sees");
    check(screen.indexOf(OPT_IN.seen[0]) < screen.indexOf(OPT_IN.turn_on), "and says it BEFORE the button that turns sharing on");
    check(screen.includes("14 of 30 segments came from other viewers"), 'the example line: "14 of 30 segments came from other viewers"');
    check(screen.includes(OPT_IN.off) && !screen.includes(OPT_IN.on), "it says it is off");
    check(await a.fits(), "390 px wide: nothing runs off the side (opt-in)");
    await a.shot("opt-in-off-narrow-light");

    // 3. "Keep it off" changes nothing and writes nothing.
    await a.page.click(`button:text-is("${OPT_IN.keep_off}")`);
    await a.page.waitForSelector("main.watch");
    check((await a.told()) === "off" && (await a.page.evaluate(() => sessionStorage.length)) === 0, '"Keep it off": still off, and no file was written');

    // 4. Turning it on: at once, sealed in the file, and the player is then started with sharing.
    await a.open("account=alice&instant=1", "#/sharing");
    await a.page.click(`button:text-is("${OPT_IN.turn_on}")`);
    await a.page.waitForFunction((on) => document.querySelector("main").innerText.includes(on), OPT_IN.on);
    const file = await a.page.evaluate(() => atob(sessionStorage.getItem("psitube-mock:alice:file") ?? ""));
    check(file.length > 0 && !file.includes("peer_sharing"), "turning it on wrote the settings file, sealed (the setting's name is not readable in it)");
    await a.shot("opt-in-on-narrow-light");
    // (Another address, so that the page is loaded anew.)
    await a.open("account=alice&instant=1&anew=1", "#/v/4");
    await a.page.waitForSelector(".player[data-sharing]");
    check((await a.told()) === "on", "after it: the player is started with sharing ON");
    const starts = (await a.page.evaluate(() => window.mock.calls)).filter((call) => call.what === "play").length;
    check(starts === 1, `and it was started ONCE, after the choice was read from the account's files (not first without sharing): ${starts}`);
    check((await a.page.evaluate(() => localStorage.length)) === 0, "nothing of the settings is kept in the browser's own store");
    check((await line(a)) === "14 of 30 segments came from other viewers", 'and the line reads "14 of 30 segments came from other viewers"');
    check((await a.page.innerText(".pays")) === "You pay the host for the 16 it sent.", 'and paying is said for the rest only: "You pay the host for the 16 it sent."');
    check((await a.page.innerText("nav.top")).includes("alice"), "standing alone, the page says who is signed in");
    await a.open("account=alice&instant=1&framed=1", "#/v/4");
    check(!(await a.page.innerText("nav.top")).includes("alice") && (await a.page.$("nav .account")) === null, "inside the dock it does not: the dock's bar already says it");
    await a.shot("watch-on-framed-narrow-light");
    await a.open("account=alice&instant=1", "#/v/4");
    await a.shot("watch-on-narrow-light");

    // 5. A page loaded anew has no copy of its own: it reads the choice from the file.
    await a.open("account=alice&instant=1", "#/sharing");
    await a.page.waitForFunction((on) => document.querySelector("main").innerText.includes(on), OPT_IN.on);
    check(true, "a page loaded anew reads the choice from the sealed file");
    // ... and turning it off holds.
    await a.page.click(`button:text-is("${OPT_IN.turn_off}")`);
    await a.page.waitForFunction((off) => document.querySelector("main").innerText.includes(off), OPT_IN.off);
    await a.open("account=alice&instant=1", "#/v/4");
    check((await a.told()) === "off" && (await line(a)) === "All 30 segments came from the host", "turned off again: the player is started with sharing off");
    await a.close();

    // 6. A browser with no RTCPeerConnection, whose account HAS sharing on: not offered, and the player is not told to share.
    const n = await person({ rtc: false });
    await n.open("account=alice&instant=1", "#/sharing");
    await n.page.evaluate(() => window.psitube.settings.set({ peer_sharing: true }));
    await n.open("account=alice&instant=1", "#/v/4");
    check((await n.told()) === "off", "no RTCPeerConnection: the player is started with sharing off though the setting says on");
    check((await n.page.$(".card.setting")) === null && (await n.page.$('nav a[href="#/sharing"]')) === null && (await n.text()).includes(OPT_IN.unavailable), "and sharing is not offered: no card, no link, one sentence saying why");
    await n.open("account=alice", "#/sharing");
    check((await n.page.$(`button:text-is("${OPT_IN.turn_on}")`)) === null, "its own screen, reached by address, has no button to turn it on");
    await n.shot("opt-in-unavailable-narrow-light");
    await n.close();

    // 7. Nobody signed in.
    const g = await person({ scheme: "dark" });
    await g.open("instant=1");
    check((await g.text()).includes("A public welcome") && !(await g.text()).includes("Harbour"), "a guest sees the public video and no other");
    await g.open("instant=1", "#/v/1");
    check((await g.told()) === "off" && (await g.text()).includes(OPT_IN.guest) && (await g.page.$(".card.setting")) === null, "a guest's player is started with sharing off, and sharing asks for a sign-in");
    await g.open("gate=1");
    check((await g.text()).includes(SIGN_IN_TO_BROWSE) && (await g.page.$(".fault")) === null, 'a node that asks for a sign-in: "Sign in to keep browsing", and nothing drawn as an error');
    check(!/\b(null|undefined)\b/.test(await g.text()), "and where the page draws nothing, it draws nothing: no \"null\" in the list's place");
    const dark = await g.page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    await g.shot("guest-gate-narrow-dark");
    await g.open("account=alice&instant=1", "#/sharing");
    await g.shot("opt-in-off-narrow-dark");
    await g.close();

    // 8. Wide, and the two schemes.
    const w = await person({ width: 1100, height: 800 });
    await w.open("account=alice&instant=1");
    const light = await w.page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    check(light !== dark, `the device's scheme is honoured: light ${light}, dark ${dark}`);
    check((await w.page.evaluate(() => getComputedStyle(document.querySelector(".grid")).gridTemplateColumns.split(" ").length)) === 3, "wide: the videos are three across");
    await w.shot("latest-wide-light");
    await w.open("account=alice&instant=1", "#/sharing");
    await w.shot("opt-in-off-wide-light");
    await w.close();
    const m = await person({ width: 700 });
    await m.open("account=alice&instant=1");
    check((await m.page.evaluate(() => getComputedStyle(document.querySelector(".grid")).gridTemplateColumns.split(" ").length)) === 1 && (await m.fits()), "700 px: one column");
    await m.close();

    // 9. A HOST THIS APP MAY NOT CONTACT YET. The player is not started (starting it contacts the host), nothing
    //    is asked until the person presses, and the question is put inside that press.
    const calls = (p) => p.page.evaluate(() => window.mock.calls);
    const r = await person();
    await r.open("account=alice&instant=1&reach=no", "#/v/4");
    await r.page.waitForSelector(".card.reach");
    check((await calls(r)).length === 0, `not allowed yet: the player was not started and no question was put (${JSON.stringify(await calls(r))})`);
    check((await r.told()) === null && (await r.page.$("video")) === null, "and no player stands in the page");
    check((await r.text()).includes(REACH.kept("files.hosta.example")) && (await r.text()).includes(REACH.not_yet), "the page says where the video is kept and that nothing was asked of that host");
    check(await r.fits(), "390 px wide: nothing runs off the side (host not allowed)");
    await r.shot("reach-ask-narrow-light");
    await r.page.click(`button:text-is("${REACH.allow("files.hosta.example")}")`);
    await line(r);
    const after = await calls(r);
    check(after.length === 2 && after[0].what === "ask files.hosta.example" && after[0].pressed === true && after[1].what === "play", `the press put the question, inside the press, and after the yes the player started (${JSON.stringify(after)})`);
    // The dock says no: still no player, and the page says so.
    await r.open("account=alice&instant=1&reach=refuse", "#/v/4");
    await r.page.click(".card.reach button");
    await r.page.waitForSelector(".card.reach [role=status]:not([hidden])");
    check((await r.page.innerText(".card.reach [role=status]")) === REACH.no && !(await calls(r)).some((c) => c.what === "play"), "the dock answers no: the page says so and the player is not started");
    await r.shot("reach-no-narrow-light");
    // Not in the dock: there is nobody to ask; the player is tried (and the plugin's own refusal is what would be read).
    await r.open("account=alice&instant=1&reach=nodock", "#/v/4");
    await line(r);
    check((await r.page.$(".card.reach")) === null && (await calls(r)).map((c) => c.what).join() === "play", "standing alone, no question is offered");
    await r.open("account=alice&instant=1&kept=0", "#/v/4");
    await r.page.waitForFunction((text) => document.querySelector("main").innerText.includes(text), REACH.nowhere);
    check((await calls(r)).length === 0, "a video kept at no host that can be reached: said, and nothing started");

    // 9b. WHOSE HOST IT IS (the owner's rule): the account's own host and a producer's are reached with no question;
    //     another registered host goes through Home's question, and the page says what a yes means BEFORE its button.
    for (const kind of ["own", "producer"]) {
        await r.open(`account=alice&instant=1&reach=no&kind=${kind}`, "#/v/4");
        await line(r);
        check((await r.page.$(".card.reach")) === null && (await calls(r)).map((c) => c.what).join() === "play", `a video at ${kind === "own" ? "one of the account's own hosts" : "a producer's host"}: it plays, no card, no question put`);
    }
    await r.open("account=alice&instant=1&reach=no&kind=other", "#/v/4");
    await r.page.waitForSelector(".card.reach");
    const card = await r.page.innerText(".card.reach");
    check((await calls(r)).length === 0 && card.includes(REACH.other) && card.indexOf(REACH.other) < card.indexOf(REACH.allow("files.hosta.example")), "a video at another registered host: nothing started, and the page says it sees your address and account and that you pay it, BEFORE the button");
    await r.shot("reach-other-narrow-light");
    await r.open("account=alice&instant=1&reach=no", "#/v/4");
    await r.page.waitForSelector(".card.reach");
    check(!(await r.page.innerText(".card.reach")).includes(REACH.other), "where the page does not know whose host it is, it does not say whose it is not");

    // 10. PUBLISHING A PREPARED VIDEO: each file stored at the account's own host, adopted at the level chosen, then the record.
    const three = [1, 2, 3].map((n) => ({ name: `block-${n}`, mimeType: "application/octet-stream", buffer: Buffer.alloc(1000 * n, n) }));
    await r.open("account=alice", "#/publish");
    await r.page.waitForSelector("#go:not([hidden])");
    await r.page.check("input[name=kind][value=prepared]");
    check((await r.page.$eval("input[name=read]:checked", (e) => e.value)) === "2" && (await r.page.innerText(".pays")) === PUBLISH.pays, "the level already chosen is anyone signed in, and who pays is said");
    await r.page.click("#go");
    check((await r.page.innerText(".fault")) === PUBLISH.need && (await calls(r)).length === 0, "no files or no title: said, and nothing is stored");
    await r.page.setInputFiles("#files", three);
    await r.page.fill("#title", "  First light  ");
    check(await r.fits(), "390 px wide: nothing runs off the side (publish)");
    await r.shot("publish-narrow-light");
    await r.page.click("#go");
    await r.page.waitForFunction(() => window.mock.published.length === 1);
    const did = (await calls(r)).map((c) => c.what);
    check(did.join() === "keep hosta,keep hosta,keep hosta,adopt hosta 2,publish", `three files stored, then adopted, then published, in that order (${did})`);
    const record = await r.page.evaluate(() => window.mock.published[0]);
    check(record.title === "First light" && record.read === 2 && record.hosts.join() === "hosta" && record.duration_ms === 60000 && record.width === 640 && record.manifest.length === 72, `the record says what the host adopted (${JSON.stringify(record)})`);
    await r.page.waitForSelector("main.latest .grid");
    check((await r.text()).includes("First light"), "and the page goes to the videos, where it is");
    // Only me, at the other host; a file too large; a host that does not take them.
    // (Another address, so that the page is loaded anew and what the hooks wrote down starts empty.)
    await r.open("account=alice&again=1", "#/publish");
    await r.page.waitForSelector("#go:not([hidden])");
    await r.page.check("input[name=kind][value=prepared]");
    await r.page.setInputFiles("#files", [...three, { name: "huge", mimeType: "application/octet-stream", buffer: Buffer.alloc(1_040_001) }]);
    await r.page.fill("#title", "Mine");
    await r.page.click("#go");
    check((await r.page.innerText(".fault")) === PUBLISH.too_big("huge") && (await calls(r)).length === 0, "a file over a block's bound: said by name, and nothing is stored");
    await r.page.setInputFiles("#files", three);
    await r.page.selectOption("#host", "hostb");
    await r.page.check("input[name=read][value='3']");
    check((await r.page.innerText(".pays")) === PUBLISH.pays_me, "only you: who pays is said for that");
    await r.page.click("#go");
    await r.page.waitForFunction(() => window.mock.published.length === 1);
    check((await calls(r)).map((c) => c.what).slice(-2).join() === "adopt hostb 3,publish" && (await r.page.evaluate(() => window.mock.published[0].read)) === 3, "the host and the level chosen are the ones used");
    await r.open("account=alice&bad=1", "#/publish");
    await r.page.waitForSelector("#go:not([hidden])");
    await r.page.check("input[name=kind][value=prepared]");
    await r.page.setInputFiles("#files", three);
    await r.page.fill("#title", "Not one video");
    await r.page.click("#go");
    await r.page.waitForSelector(".fault:not([hidden])");
    const failed = (await calls(r)).map((c) => c.what);
    check((await r.page.innerText(".fault")).startsWith("The video was not published: one manifest") && failed.at(-1) === "give up hosta" && !failed.includes("publish"), `the host does not take them: said, what was stored is given up, and no record is published (${failed})`);
    check(!(await r.page.$eval("#go", (e) => e.disabled)), "and Publish can be pressed again");
    await r.shot("publish-failed-narrow-light");
    // The host may not be contacted yet: the asking button stands in Publish's place, and nothing is stored before the yes.
    await r.open("account=alice&reach=no", "#/publish");
    await r.page.waitForSelector(".card.reach");
    check(!(await r.page.isVisible("#go")) && (await calls(r)).length === 0 && (await r.text()).includes(REACH.will_keep("files.hosta.example")), "host not allowed: there is no Publish button to press, nothing was asked, and the page says where the video would be kept");
    await r.shot("publish-reach-narrow-light");
    await r.page.click(".card.reach button");
    await r.page.waitForSelector("#go:not([hidden])");
    await r.page.check("input[name=kind][value=prepared]");
    check((await calls(r)).length === 1 && (await calls(r))[0].pressed === true && (await r.page.$(".card.reach")) === null, "after the person's yes Publish is there");
    await r.open("account=alice&hosts=0", "#/publish");
    await r.page.waitForFunction((text) => document.querySelector("main").innerText.includes(text), PUBLISH.no_hosts);
    check((await r.page.$("#go")) === null, "no host of one's own: said, and no form");
    await r.open("", "#/publish");
    check((await r.text()).includes(SIGN_IN_TO_BROWSE) && (await r.page.$("#go")) === null && (await r.page.$('nav a[href="#/publish"]')) === null, "nobody signed in: no form and no link to it");
    await r.close();

    // 11. PUBLISHING AN ORDINARY VIDEO FILE: THE REAL CUTTER, in its own thread, with the library the site carries;
    //     the hooks are still the dummy ones (what is stored is kept in the page for this walk to look at).
    const c = await person();
    const publishFile = async (query, file, title = "A file") => {
        await c.open(`account=alice&${query}`, "#/publish");
        await c.page.waitForSelector("#go:not([hidden])");
        await c.page.evaluate(() => {
            window.said = [];
            new MutationObserver(() => window.said.push(document.querySelector("p.source").textContent)).observe(document.querySelector("p.source"), { childList: true, characterData: true, subtree: true });
        });
        await c.page.setInputFiles("#file", file);
        await c.page.fill("#title", title);
        await c.page.click("#go");
    };
    const refusedAs = async (query, file, words, what) => {
        await publishFile(query, file);
        await c.page.waitForSelector(".fault:not([hidden])");
        const says = await c.page.innerText(".fault");
        // (A thread that is ended while it spins is gone a moment later: looked for up to three seconds.)
        for (let n = 0; n < 30 && c.page.workers().length > 0; n++) await new Promise((done) => setTimeout(done, 100));
        // (Giving up tells the plugin to forget the upload; nothing else may have been called.)
        check(says === words && (await calls(c)).every((call) => call.what === "give up hosta") && !(await c.page.$eval("#go", (e) => e.disabled)) && c.page.workers().length === 0, `${what}: "${says.slice(0, 150)}"; nothing was stored, Publish can be pressed again, and the cutter's thread is ended`);
    };
    await c.open("account=alice", "#/publish");
    await c.page.waitForSelector("#go:not([hidden])");
    check((await c.page.$eval("input[name=kind]:checked", (e) => e.value)) === "file" && (await c.page.isVisible("#file")) && !(await c.page.isVisible("#files")) && (await c.text()).includes(PUBLISH.lead), "the choice already made is a video file, and the page says what kind it takes and that nothing is converted");
    check(await c.fits(), "390 px wide: nothing runs off the side (publish a file)");
    await c.shot("publish-file-narrow-light");
    await publishFile("first=1", path.join(mp4, "ok.mp4"), "Harbour");
    await c.page.waitForFunction(() => window.mock.published.length === 1);
    const order = (await calls(c)).map((call) => call.what).join();
    check(order === "keep hosta,keep hosta,keep hosta,keep hosta,keep hosta,write hosta,adopt hosta 2,publish", `an ordinary MP4: its init and four segments stored one by one, then the manifest written, then adopted, then published (${order})`);
    const made = await c.page.evaluate(() => ({ cut: window.mock.cut, most: window.mock.most, kept: window.mock.kept.map((b) => ({ bytes: b.length, starts: String.fromCharCode(...b.slice(4, 8)) })), said: window.said, record: window.mock.published[0] }));
    check(JSON.stringify(made.cut) === JSON.stringify({ codecs: "avc1.4d401e,mp4a.40.2", width: 640, height: 360, segments: [2, 3, 4, 5].map((n, i) => ({ cid: `id-${n}`, duration_ms: [4000, 4000, 3000, 1033][i] })), init: "id-1" }), `the manifest is asked for with the ids the host answered, in order, and each segment's length: ${JSON.stringify(made.cut)}`);
    check(made.kept[0].starts === "ftyp" && made.kept.slice(1).every((k) => k.starts === "moof") && made.kept.every((k) => k.bytes <= 1_040_000) && made.most === 1, `the init, then fragments, each at most one block (${made.kept.map((k) => k.bytes)}), and never two being stored at once`);
    check(made.said.includes(PUBLISH.reading) && made.said.includes(PUBLISH.cutting(1, 4)) && made.said.includes(PUBLISH.cutting(4, 4)) && made.said.indexOf(PUBLISH.cutting(4, 4)) < made.said.indexOf(PUBLISH.adopting), `the page said how far it was (${[...new Set(made.said)].join(" | ")})`);
    check(made.record.title === "Harbour" && made.record.duration_ms === 12033 && made.record.width === 640 && c.page.workers().length === 0, "the record says the cut video's length and size, and the cutter's thread is ended");
    // WHAT WAS MADE PLAYS IN THIS BROWSER: the pieces, as stored, given to a player in the order of the manifest, in
    // the box the page's player stands a video in (`.player .screen`), and told the init as the player is (turn.mjs).
    const play = () =>
        c.page.evaluate(async () => {
            const { turnIfNeeded } = await import("/src/turn.mjs");
            const { PLAYER } = await import("/src/words.mjs");
            const frame = Object.assign(document.createElement("div"), { className: "player" });
            const screen = Object.assign(document.createElement("div"), { className: "screen" });
            const video = Object.assign(document.createElement("video"), { muted: true, controls: true });
            screen.append(video);
            frame.append(screen);
            document.querySelector("main").replaceChildren(frame);
            const source = new MediaSource();
            video.src = URL.createObjectURL(source);
            await new Promise((open) => source.addEventListener("sourceopen", open, { once: true }));
            const type = `video/mp4; codecs="${window.mock.cut.codecs}"`;
            const buffer = source.addSourceBuffer(type);
            for (const piece of window.mock.kept) {
                buffer.appendBuffer(piece);
                await new Promise((done, fail) => (buffer.addEventListener("updateend", done, { once: true }), buffer.addEventListener("error", () => fail(new Error("the browser refused a piece")), { once: true })));
                if (piece === window.mock.kept[0]) await turnIfNeeded(window, screen, video, piece, PLAYER);
            }
            source.endOfStream();
            await video.play();
            await new Promise((done) => setTimeout(done, 1500));
            video.currentTime = 9.5;
            await new Promise((done) => video.addEventListener("seeked", done, { once: true }));
            await new Promise((done) => setTimeout(done, 700));
            return { supported: MediaSource.isTypeSupported(type), buffered: video.buffered.length === 1 ? [video.buffered.start(0), video.buffered.end(0)] : `${video.buffered.length} ranges`, width: video.videoWidth, height: video.videoHeight, time: video.currentTime, decoded: video.getVideoPlaybackQuality().totalVideoFrames, error: video.error?.message ?? null, turned: screen.dataset.turn ?? null };
        });
    // WHAT IS ON THE SCREEN: the bars of ffmpeg's test pattern (cyan, magenta, blue, yellow... across the picture as
    // it was filmed), read from a picture of the player's box, taken with no controls over it. `cyan`: the side of
    // the box the cyan bar is at; `tall`: the picture stands 9 wide by 16 high in the box, else it fills it.
    const bars = async (cyan, tall) => {
        await c.page.evaluate(() => {
            const video = document.querySelector(".player video");
            video.pause();
            // (Always the same picture of the video: the pattern has things in it that move.)
            video.currentTime = 2;
            window.had = video.controls;
            video.controls = false;
            document.querySelector(".player .controls")?.style.setProperty("visibility", "hidden");
        });
        await c.page.waitForFunction(() => !document.querySelector(".player video").seeking);
        await new Promise((done) => setTimeout(done, 300));
        const seen = png(await c.page.locator(".player .screen").screenshot());
        await c.page.evaluate(() => {
            document.querySelector(".player video").controls = window.had;
            document.querySelector(".player .controls")?.style.removeProperty("visibility");
        });
        // (The picture is whole inside the box and in its middle: how much of the box it takes, each way.)
        const shape = tall ? 9 / 16 : 16 / 9;
        const [wide, high] = seen.width / seen.height > shape ? [(seen.height * shape) / seen.width, 1] : [1, seen.width / shape / seen.height];
        const at = (x, y) => seen.about(0.5 + (x - 0.5) * wide, 0.5 + (y - 0.5) * high);
        return [0.08, 0.3, 0.45, 0.6]
            .map((far) => (cyan === "bottom" || cyan === "right" ? 1 - far : far))
            .map((far) => bar(cyan === "top" || cyan === "bottom" ? at(0.15, far) : at(far, 0.3)))
            .join(",");
    };
    const BARS = "cyan,magenta,blue,yellow";
    const played = await play();
    check(played.supported && played.error === null && Array.isArray(played.buffered) && played.buffered[0] < 0.1 && Math.abs(played.buffered[1] - 12.03) < 0.1 && played.width === 640 && played.height === 360 && played.time > 9.6 && played.decoded > 20, `and it plays here from its pieces, from the start and after a seek to 9.5 s: ${JSON.stringify(played)}`);
    check((await bars("right", false)) === BARS && played.turned === null && (await c.page.$eval(".player video", (e) => e.controls)), `a video that says no turn is shown as it is, with the browser's own controls: ${await bars("right", false)}`);
    await c.shot("publish-file-done-narrow-light");

    // A PHONE HELD SIDEWAYS, uneven frames, no sound, a second sound track.
    await publishFile("second=1", path.join(mp4, "rotated.mp4"));
    await c.page.waitForFunction(() => window.mock.published.length === 1);
    await play();
    check((await c.page.evaluate(() => [window.mock.cut.width, window.mock.cut.height].join("x"))) === "360x640", "a video held sideways is said to be 360x640");
    // HELD SIDEWAYS, THE OTHER WAY, AND UPSIDE DOWN: UPRIGHT ON THE SCREEN, by the browser's turn or by the page's (never both, never neither).
    for (const [name, cyan, tall] of [["rotated.mp4", "top", true], ["turned-other.mp4", "bottom", true], ["turned-over.mp4", "left", false]]) {
        if (name !== "rotated.mp4") {
            await publishFile(`turn=${name}`, path.join(mp4, name));
            await c.page.waitForFunction(() => window.mock.published.length === 1);
            await play();
        }
        const is = await c.page.evaluate(async () => {
            const { browserTurns } = await import("/src/turn.mjs");
            const [screen, video] = [document.querySelector(".player .screen"), document.querySelector(".player video")];
            const box = (e) => ((r) => [r.width, r.height].map(Math.round).join("x"))(e.getBoundingClientRect());
            return { browser: await browserTurns(window), page: screen.dataset.turn ?? null, own: screen.querySelector(".controls") !== null, controls: video.controls, pip: video.disablePictureInPicture, screen: box(screen), video: box(video), stated: `${video.videoWidth}x${video.videoHeight}` };
        });
        const seen = await bars(cyan, tall);
        check(seen === BARS, `${name}: UPRIGHT ON THE SCREEN (${cyan === "top" || cyan === "bottom" ? "standing" : "lying"}, the cyan bar at the ${cyan}): ${seen}; ${JSON.stringify(is)}`);
        check(is.browser ? is.page === null && is.controls && !is.own : is.page !== null && !is.controls && is.own && is.pip, `   turned ${is.browser ? "by this browser, the page leaves it and its controls alone" : `by the page (${is.page}), which draws its own controls and switches picture-in-picture off`}`);
        check(is.screen === is.video, `   and the video fills the player's box, whose shape did not change (${is.screen})`);
        if (is.browser) continue;
        // THE PAGE'S OWN CONTROLS, and the BOX made full screen (the video alone would be shown as the browser has it).
        await c.page.click(`.player .controls button:text-is("${PLAYER.play}")`);
        await c.page.waitForFunction(() => !document.querySelector(".player video").paused);
        await c.page.click(`.player .controls button:text-is("${PLAYER.pause}")`);
        await c.page.locator(".player .controls input").fill("3");
        await c.page.waitForFunction(() => Math.abs(document.querySelector(".player video").currentTime - 3) < 0.1 && !document.querySelector(".player video").seeking);
        check((await c.page.evaluate(() => document.querySelector(".player video").paused)) && (await c.page.innerText(".player .controls span")).startsWith("0:03 / 0:1"), `   its Play, Pause and place work: "${await c.page.innerText(".player .controls span")}"`);
        await c.page.click(`.player .controls button:text-is("${PLAYER.full}")`);
        const full = await c.page.waitForFunction(() => document.fullscreenElement === document.querySelector(".player .screen"), null, { timeout: 5000 }).then(() => true, () => false);
        const whole = full ? await bars(cyan, tall) : "the box did not become full screen";
        check(full && whole === BARS, `   full screen is the BOX, and the picture is upright in it: ${whole}`);
        if (full) await c.page.click(`.player .controls button:text-is("${PLAYER.leave_full}")`);
    }
    for (const [name, codecs] of [["uneven.mp4", "avc1.4d401e,mp4a.40.2"], ["silent.mp4", "avc1.4d401e"], ["phone.mov", "avc1.4d401e,mp4a.40.2"]]) {
        await publishFile(`again=${name}`, path.join(mp4, name));
        await c.page.waitForFunction(() => window.mock.published.length === 1);
        const one = await play();
        check((await c.page.evaluate(() => window.mock.cut.codecs)) === codecs && one.error === null && one.decoded > 20 && Array.isArray(one.buffered), `${name} is cut and plays here: ${JSON.stringify(one)}`);
    }
    await publishFile("third=1", path.join(mp4, "two-sounds.mp4"));
    await c.page.waitForFunction(() => window.mock.published.length === 1);
    check(true, "a file with two sound tracks is published");
    await publishFile("fourth=1&bad=1", path.join(mp4, "two-sounds.mp4"));
    await c.page.waitForSelector(".fault:not([hidden])");
    check((await c.page.innerText("#left-out")) === PUBLISH.left_out("a second sound track") && (await calls(c)).map((call) => call.what).at(-1) === "give up hosta", `and what was left out of it is said: "${await c.page.innerText("#left-out")}" (and a host that then does not take it: given up)`);

    // The host does not take the third piece: said, the cutter is ended, no more is stored, nothing is published.
    await publishFile("keepbad=3", path.join(mp4, "ok.mp4"));
    await c.page.waitForSelector(".fault:not([hidden])");
    await new Promise((done) => setTimeout(done, 400));
    const stopped = (await calls(c)).map((call) => call.what).join();
    check((await c.page.innerText(".fault")) === PUBLISH.failed("the host has no room for it") && stopped === "keep hosta,keep hosta,keep hosta,give up hosta" && c.page.workers().length === 0, `a piece the host does not take: said, no more pieces made or stored, the upload given up (${stopped})`);

    // WHAT IS NOT PUBLISHED AS IT IS: said in words with what to do, and nothing stored.
    await refusedAs("r=1", path.join(mp4, "hevc.mp4"), CUT.video_codec({ codec: "hvc1.1.6.L63.90" }), "H.265 video");
    check((await c.page.innerText(".fault")).includes("H.265 (HEVC)") && (await c.page.innerText(".fault")).includes("Most Compatible"), "   it names the format and says what to do");
    await c.shot("publish-refused-narrow-light");
    await refusedAs("r=2", path.join(mp4, "mp3.mp4"), CUT.audio_codec({ codec: "mp4a.6b" }), "MP3 sound");
    await refusedAs("r=3", path.join(mp4, "big-gop.mp4"), CUT.key_frames_heavy({ bytes: 2638438, seconds: 29 / 30 }), "too much between two key frames");
    check(/1\.0 s\) this video has 2\.6 MB/.test(await c.page.innerText(".fault")), "   with the numbers");
    // THE APP'S SETTING `span` (off in the app; ?span=1 turns it on in this page only): the same file is then cut and
    // published. (That such a cut does not PLAY whole in every browser is why the setting is off: DESIGN.md 7.5.
    // It is not walked here as if it were offered.)
    await publishFile("span=1", path.join(mp4, "big-gop.mp4"));
    await c.page.waitForFunction(() => window.mock.published.length === 1);
    const pieces = await c.page.evaluate(() => window.mock.kept.map((b) => b.length));
    check(pieces.length === 9 && pieces.every((bytes) => bytes <= 1_040_000) && (await c.page.evaluate(() => window.mock.cut.segments.length)) === 8, `with the app's setting on, the heavy file is cut into ${pieces.length - 1} segments within a block each (the largest ${Math.max(...pieces)}) and published`);
    await refusedAs("r=4", path.join(mp4, "long-gop.mp4"), CUT.key_frames_far({ seconds: 70, most: 60 }), "key frames 70 s apart");
    await refusedAs("r=5", path.join(mp4, "fragmented.mp4"), CUT.fragmented(), "a file already in fragments");
    await refusedAs("r=6", path.join(mp4, "sound-only.mp4"), CUT.no_video(), "a file with no video");
    const whole = fs.readFileSync(path.join(mp4, "ok.mp4"));
    await refusedAs("r=7", { name: "half.mp4", mimeType: "video/mp4", buffer: whole.subarray(0, whole.length >> 1) }, CUT.cut_short(), "a file cut short");
    await refusedAs("r=8", { name: "notes.mp4", mimeType: "video/mp4", buffer: Buffer.from("these are not the bytes of a video\n".repeat(400)) }, CUT.not_mp4(), "a file that is no video");
    const front = Buffer.from(fs.readFileSync(path.join(mp4, "ok-front.mp4")));
    front.writeUInt32BE(0xffffffff, front.indexOf("stsz") + 4 + 8);
    await refusedAs("r=9", { name: "hostile.mp4", mimeType: "video/mp4", buffer: front }, CUT.damaged(), "an index that says it has four thousand million pictures");
    // A FILE THAT MAKES THE READING NEVER END (a thread that never answers stands in for it): given up, in words.
    const before = Date.now();
    await refusedAs("r=10&cutter=stuck", path.join(mp4, "ok.mp4"), CUT.stopped(), "reading that never ends");
    check(Date.now() - before < 15000 && (await c.page.evaluate(() => 6 * 7)) === 42, `   given up in ${Date.now() - before} ms, and the page still answers`);
    await c.close();
    const pw = await person({ width: 1100, height: 800, scheme: "dark" });
    await pw.open("account=alice", "#/publish");
    await pw.page.waitForSelector("#go:not([hidden])");
    await pw.shot("publish-wide-dark");
    await pw.open("account=alice&instant=1&reach=no", "#/v/4");
    await pw.page.waitForSelector(".card.reach");
    await pw.shot("reach-ask-wide-dark");
    await pw.close();

    check(outside.length === 0, `no address but 127.0.0.1 was asked for (${outside.length})`);
} catch (error) {
    bad++;
    console.log(`FAIL ${error.stack}`);
}
await browser.close();
await server.close();
console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
