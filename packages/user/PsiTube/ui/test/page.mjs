// THE PAGE IN A BROWSER, against the dummy hooks: what a person sees and
// what the player is told, in each state. Headless Chrome for Testing from
// Playwright's cache, every address but 127.0.0.1 refused.
//   PLAYWRIGHT_CORE=<directory of playwright-core> node test/page.mjs [directory for pictures]
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { serve } from "../mock/serve.mjs";
import { OPT_IN, SIGN_IN_TO_BROWSE } from "../src/words.mjs";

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

    check(outside.length === 0, `no address but 127.0.0.1 was asked for (${outside.length})`);
} catch (error) {
    bad++;
    console.log(`FAIL ${error.stack}`);
}
await browser.close();
await server.close();
console.log(bad ? `\n${bad} failed` : "\nall passed");
process.exit(bad ? 1 : 0);
