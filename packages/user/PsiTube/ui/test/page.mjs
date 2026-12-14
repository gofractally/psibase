// THE PAGE IN A BROWSER, against the dummy hooks: what a person sees and
// what the player is told, in each state. Headless Chrome for Testing from
// Playwright's cache, every address but 127.0.0.1 refused.
//   PLAYWRIGHT_CORE=<directory of playwright-core> node test/page.mjs [directory for pictures]
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { serve } from "../mock/serve.mjs";
import { OPT_IN, PUBLISH, REACH, SIGN_IN_TO_BROWSE } from "../src/words.mjs";

if (!process.env.PLAYWRIGHT_CORE) {
    console.error("usage: PLAYWRIGHT_CORE=<directory of playwright-core> node test/page.mjs [directory for pictures]");
    process.exit(2);
}
const shots = process.argv[2] ?? null;
if (shots) fs.mkdirSync(shots, { recursive: true });
const { chromium } = await import(pathToFileURL(path.join(process.env.PLAYWRIGHT_CORE, "index.mjs")).href);
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

let bad = 0;
const check = (ok, what) => (ok || bad++, console.log(`${ok ? "ok  " : "FAIL"} ${what}`));
const server = await serve();
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1"] });
const outside = [];

/** A person's browser: its own storage. `rtc: false`: a browser with no RTCPeerConnection at all. */
const person = async ({ width = 390, height = 800, scheme = "light", rtc = true } = {}) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme });
    await context.route("**/*", (route) => (new URL(route.request().url()).hostname === "127.0.0.1" ? route.continue() : (outside.push(route.request().url()), route.abort())));
    if (!rtc) await context.addInitScript(() => delete window.RTCPeerConnection);
    const page = await context.newPage();
    page.on("pageerror", (error) => (bad++, console.log(`FAIL page error: ${error.message}`)));
    const open = async (query, hash = "") => {
        await page.goto(`${server.origin}/?${query}${hash}`);
        await page.waitForSelector("main");
    };
    const text = () => page.evaluate(() => document.querySelector("main").innerText);
    const told = () => page.evaluate(() => document.querySelector(".player")?.dataset.sharing ?? null);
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
    await a.open("account=alice&instant=1", "#/v/4");
    check((await a.told()) === "on", "after it: the player is started with sharing ON");
    check((await line(a)) === "14 of 30 segments came from other viewers", 'and the line reads "14 of 30 segments came from other viewers"');
    check((await a.page.innerText(".pays")) === "You pay the host for the 16 it sent.", 'and paying is said for the rest only: "You pay the host for the 16 it sent."');
    check((await a.page.innerText("nav.top")).includes("alice"), "standing alone, the page says who is signed in");
    await a.open("account=alice&instant=1&framed=1", "#/v/4");
    check(!(await a.page.innerText("nav.top")).includes("alice") && (await a.page.$("nav .account")) === null, "inside the dock it does not: the dock's bar already says it");
    await a.shot("watch-on-framed-narrow-light");
    await a.open("account=alice&instant=1", "#/v/4");
    await a.shot("watch-on-narrow-light");

    // 5. Another device of the same account (the same files, a fresh cache) reads the choice from the file.
    await a.page.evaluate(() => localStorage.clear());
    await a.open("account=alice&instant=1", "#/sharing");
    await a.page.waitForFunction((on) => document.querySelector("main").innerText.includes(on), OPT_IN.on);
    check(true, "a device with no copy of its own reads the choice from the sealed file");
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
    check((await calls(r)).length === 1 && (await calls(r))[0].pressed === true && (await r.page.$(".card.reach")) === null, "after the person's yes Publish is there");
    await r.open("account=alice&hosts=0", "#/publish");
    await r.page.waitForFunction((text) => document.querySelector("main").innerText.includes(text), PUBLISH.no_hosts);
    check((await r.page.$("#go")) === null, "no host of one's own: said, and no form");
    await r.open("", "#/publish");
    check((await r.text()).includes(SIGN_IN_TO_BROWSE) && (await r.page.$("#go")) === null && (await r.page.$('nav a[href="#/publish"]')) === null, "nobody signed in: no form and no link to it");
    await r.close();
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
