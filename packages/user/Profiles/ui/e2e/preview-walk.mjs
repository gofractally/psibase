// THE PICTURE JUST CHOSEN IS SHOWN FROM THE DEVICE WHILE IT IS BEING SAVED: the Profile page under the policy its
// own package sets for its site, on dummy hooks, in a headless browser. Nothing is listened on and nothing leaves
// the machine: every request of the page is answered here (`route`).
//
// WHY. A picture just chosen is drawn from its bytes (an address the browser makes for them, `blob:…`) until the
// network has it, and from the network's address after that. What a page may draw a picture from is said by its
// site's policy (Content-Security-Policy, `img-src`), which Profiles' package sets whole for its own site
// (../../service/Cargo.toml: `sites::setcsp`). That policy did not name `blob:`: the browser blocked the picture
// from the device, said so in the console, and the person saw no picture until the network's came. The unit tests
// do not see it (happy-dom keeps no policy), and the node walks read the picture's address, not whether it is drawn.
//
// WHERE THE PAGE IS. An app is used in Home, never at its own address (gofractally/psibase#2892): the walk's own
// Home (`HOME_PAGE`: a frame of the app for the place its address names, as Home's page makes one) is where the page
// is opened, and what is pressed and read is in that frame (../../../Home/ui/e2e/in-home.mjs). The policy's
// `frame-ancestors` is the browser's to keep there too. (The mock has no library and hands no tab over: that the
// page's entry does at its own address is src/main.test.ts.)
//
// WHAT IS WALKED. The page is the mock's build (`yarn mock`: ../mock-dist/index.html, the page with the dummy
// hooks: alice, sample data, a change confirmed after a moment). It is served with THE POLICY READ FROM THE
// PACKAGE'S OWN FILE, its `{{root}}` written out as the Sites service writes it. (The mock's one script is in the
// page itself, which the policy forbids, as it should: here it is served beside the page as a file of the site, as
// a build's script is.) Each on a line of its own ("ok" / "FAIL"):
//   1  the page is drawn for alice under the policy, in Home's frame
//   2  a picture is chosen in the browser's own chooser: it is drawn from the device while "Saving…" shows, and
//      from the network's address once the network has it
//   3  the browser blocked nothing by the policy, and the console said nothing
//   4  the policy still keeps out a picture from an address that is not the site's
//
//   cd packages/user/Profiles/ui && yarn mock
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> [ENGINE=webkit] node e2e/preview-walk.mjs
//   POLICY=<a Cargo.toml> for another package file than the tree's; MOCK=<a page> for another build of the mock;
//   CHROME=<path> for another Chromium.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { appIn } from "../../../Home/ui/e2e/in-home.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
const MOCK = process.env.MOCK ?? path.join(here, "../mock-dist/index.html");
const POLICY = process.env.POLICY ?? path.join(here, "../../service/Cargo.toml");
const ROOT = "psibase.test";
const APP = `https://profiles.${ROOT}`;
const HOME = `https://home.${ROOT}`;
/** The walk's Home: the app's page in a frame of the stage, for the place the address names (`/@profiles<path>`). */
const HOME_PAGE = `<!doctype html><meta charset="utf-8"><title>Home (the walk's)</title><body style="margin:0">
<div id="stage"></div><script>
const place = /^\\/@profiles(\\/.*)?$/.exec(location.pathname);
if (place) {
  const app = document.createElement("iframe");
  app.dataset.app = "profiles"; app.style = "width:100%;height:100vh;border:0";
  app.src = "${APP}" + (place[1] ?? "/") + location.search + location.hash;
  document.getElementById("stage").append(app);
}
</script>`;
const ELSEWHERE = `https://elsewhere.${ROOT}`;
const T = 20000;
/** A picture to choose, and what the walk's network answers for one: a PNG of one red dot. */
const PICTURE = { name: "walker.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64") };

const notStarted = (why) => {
    console.error(`not started: ${why} (see the top of this file)`);
    process.exit(2);
};
if (!process.env.PLAYWRIGHT_CORE) notStarted("PLAYWRIGHT_CORE is not set");
if (!fs.existsSync(MOCK)) notStarted(`the mock is not built: ${MOCK}`);

// ------------------------------------------------------------------ the policy, as the package sets it
const sets = [...fs.readFileSync(POLICY, "utf8").matchAll(/service = "sites", method = "setcsp", data = \{ path = "([^"]*)", csp = "([^"]*)" \}/g)];
if (sets.length !== 1 || sets[0][1] !== "*") notStarted(`${POLICY} sets a policy for the whole site ${sets.length} times, not once`);
const policy = sets[0][2].replaceAll("{{root}}", ROOT);
const directive = (name) => policy.split(";").map((part) => part.trim()).find((part) => part.startsWith(`${name} `)) ?? "";

// ------------------------------------------------------------------ the page, with its script beside it
const mock = fs.readFileSync(MOCK, "utf8");
const inPage = mock.match(/<script>([\s\S]*?)<\/script>/);
if (!inPage || mock.split("<script").length !== 2) notStarted("the mock's page does not hold exactly one script");
const html = mock.replace(inPage[0], () => '<script src="/mock.js"></script>');
const script = inPage[1];

// ------------------------------------------------------------------ the browser
const pw = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "package.json"))("playwright-core");
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = ENGINE === "webkit" ? await pw.webkit.launch({ headless: true }) : await pw.chromium.launch({ executablePath: exe, headless: true });
const from = Date.now();
const counts = { ok: 0, fail: 0 };
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const step = async (label, fn) => {
    try {
        const said = await fn();
        counts.ok += 1;
        console.log(`ok   [${ENGINE}] ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        counts.fail += 1;
        console.log(`FAIL [${ENGINE}] ${label} — ${String(e?.message ?? e).slice(0, 2000)}`);
    }
};
try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    /** What the page asked for that is neither its site's nor the walk's other address (answered "not found", which the console says). */
    const strays = [];
    // (Every request that would go to a network is answered here. An address the browser itself made for bytes it
    // holds, `blob:`, is no such request and is left to the browser: WebKit hands those here too.)
    await context.route((url) => url.protocol !== "blob:" && url.protocol !== "data:", (route) => {
        const url = new URL(route.request().url());
        const headers = { "Content-Security-Policy": policy };
        if (url.origin === HOME) return route.fulfill({ contentType: "text/html", body: HOME_PAGE });
        if (url.origin === APP && url.pathname === "/") return route.fulfill({ contentType: "text/html", body: html, headers });
        if (url.origin === APP && url.pathname === "/mock.js") return route.fulfill({ contentType: "text/javascript", body: script, headers });
        if (url.origin === APP && url.pathname === "/avatar/alice") return route.fulfill({ contentType: PICTURE.mimeType, body: PICTURE.buffer, headers });
        if (url.origin === ELSEWHERE) return route.fulfill({ contentType: PICTURE.mimeType, body: PICTURE.buffer });
        strays.push(`${url.origin}${url.pathname}`);
        return route.fulfill({ status: 404, contentType: "text/plain", body: "" });
    });
    // WHAT THE PAGE DRAWS AND WHAT THE BROWSER BLOCKS is written down in the page as it happens: each picture of the
    // person's face when it is drawn or fails (from where, whether it is drawn, whether "Saving…" shows then), and
    // each thing the policy kept out.
    await context.addInitScript(() => {
        const seen = (window.__seen = { pictures: [], blocked: [] });
        document.addEventListener("securitypolicyviolation", (e) => seen.blocked.push(`${e.effectiveDirective}: ${e.blockedURI}`));
        const picture = (loaded) => (e) => {
            const img = e.target;
            if (!(img instanceof HTMLImageElement)) return;
            const src = img.getAttribute("src") ?? "";
            const one = { from: src.startsWith("blob:") ? "the device" : src, drawn: loaded && img.naturalWidth > 0, saving: !document.getElementById("pending")?.hidden };
            if (img.closest("#face")) seen.pictures.push(one);
            else (seen.others ??= []).push(one);
        };
        document.addEventListener("load", picture(true), true);
        document.addEventListener("error", picture(false), true);
    });
    const tab = await context.newPage();
    const consoleSaid = [];
    tab.on("console", (m) => (m.type() === "error" || /content security policy/i.test(m.text())) && consoleSaid.push(m.text().slice(0, 300)));
    tab.on("pageerror", (e) => consoleSaid.push(`(error) ${String(e?.message ?? e).slice(0, 300)}`));
    // `view`: the tab, answering as the app's document while Home shows it (in-home.mjs `asPage`).
    const app = appIn(tab, "profiles", ROOT);
    const view = app.asPage();

    await step("1. the page is drawn for alice under the policy Profiles' package sets for its site", async () => {
        check(directive("img-src"), `the policy says nothing of pictures: "${policy}"`);
        await tab.goto(`${HOME}/@profiles/`);
        await app.shown();
        check(app.where() === "home", `the page is ${app.where() ?? "nowhere"}, not in Home's frame, at ${tab.url()}`);
        await view.locator("#choose-picture:not([disabled])").waitFor({ state: "visible", timeout: T });
        const account = (await view.locator("#shown-account").innerText()).trim();
        check(account === "@alice", `the page is drawn for "${account}", not @alice`);
        return `"${directive("img-src")}"`;
    });
    await step('2. a picture is chosen: it is drawn from the device while "Saving…" shows, and from the network\'s address once the network has it', async () => {
        const chooser = tab.waitForEvent("filechooser", { timeout: T });
        // (Where the press below fails, the chooser never comes: said by the step, not by a promise nobody awaits.)
        chooser.catch(() => {});
        await view.locator("#choose-picture").click();
        await (await chooser).setFiles(PICTURE);
        const network = (p) => p.from !== "the device";
        const pictures = await (await view.waitForFunction(() => (window.__seen.pictures.some((p) => p.from !== "the device") ? window.__seen.pictures : undefined), null, { timeout: T })).jsonValue();
        const said = `the face's pictures, in order: ${JSON.stringify(pictures)}`;
        const device = pictures.filter((p) => !network(p));
        check(device.length > 0, `no picture from the device was shown before the network's: ${said}`);
        check(device.every((p) => p.drawn && p.saving), `the picture just chosen was not drawn from the device while it was being saved: ${said}`);
        const last = pictures.at(-1);
        check(network(last) && last.from.split("?")[0] === "/avatar/alice" && last.drawn && !last.saving, `the picture is not drawn from the network's address once the network has it: ${said}`);
        return said;
    });
    await step("3. the browser blocked nothing by the policy, and the console said nothing", async () => {
        const blocked = await view.evaluate(() => window.__seen.blocked);
        check(blocked.length === 0 && consoleSaid.length === 0, `the policy kept out: ${JSON.stringify(blocked)}; the console said: ${JSON.stringify(consoleSaid)}${strays.length ? `; the page asked for ${JSON.stringify(strays)}, which is not the site's` : ""}`);
    });
    await step("4. the policy still keeps out a picture from an address that is not the site's", async () => {
        const address = `${ELSEWHERE}/picture.png`;
        const before = (await view.evaluate(() => window.__seen.blocked)).length;
        await view.evaluate((address) => {
            const img = document.createElement("img");
            document.body.append(img);
            img.src = address;
        }, address);
        // (Drawn, or failed and the policy's word of it has come: the two are not said in a fixed order.)
        const came = await (
            await view.waitForFunction(
                (before) => {
                    const one = window.__seen.others?.[0];
                    return one && (one.drawn || window.__seen.blocked.length > before) ? { drawn: one.drawn, blocked: window.__seen.blocked.slice(before) } : undefined;
                },
                before,
                { timeout: T },
            )
        ).jsonValue();
        check(!came.drawn && came.blocked.length === 1 && came.blocked[0].startsWith("img-src: "), `a picture at ${address}: ${came.drawn ? "DRAWN" : "not drawn"}; the policy kept out ${JSON.stringify(came.blocked)}`);
        return `not drawn; kept out by ${JSON.stringify(came.blocked)}`;
    });
} catch (e) {
    counts.fail += 1;
    console.log(`FAIL [${ENGINE}] the walk itself: ${e?.stack ?? e}`);
} finally {
    await browser.close().catch(() => {});
    console.log(`profiles preview walk ${ENGINE}: ${counts.ok} passed, ${counts.fail} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail ? 1 : 0;
}
