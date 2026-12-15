// The network's front page for a visitor and for an account
// (gofractally/psibase#2329; the landing page's content,
// gofractally/psibase#2422). In Chromium with a virtual passkey, against a
// running node that requires an identity, with `www` installed and the
// bare name pointed at it (tools/tokens-demo/demo-chain.sh), whose
// sign-up service uses the development provider, a stand-in with a page
// (#login, #approve) or pages of its own (x-signup).
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node landing.mjs <port> [name]
//
// The rules it holds the pages to:
//   - a visitor who is not signed in gets the landing page at www and at
//     the network's bare name: no sign-in page, no supervisor, no error,
//     nothing refused by the content policy and nothing asked of a host
//     outside the network;
//   - the page is a file of www's site in Files, and comes with the policy
//     of the site's `_csp` file (../../site-settings/_csp), word for word;
//   - the host of the network's name (NETWORK_NAME, default `network`,
//     which the Www package sets) answers a redirect that a browser does
//     not keep, to www's host with the path and the query: a visitor who
//     opens it gets the landing page, and the address bar says www;
//   - the landing page shows every part it has, each with its heading; its
//     stories take turns, stand still when paused and go on when played,
//     and stand still for someone who asked for less motion; the
//     permission example answers each of its four buttons, for each app;
//   - Sign in and Create your account lead to sign-in from the bar, the
//     hero and the closing; the featured apps lead to the apps;
//   - the signing case files (/signing.html) open from it and lead back;
//   - someone signed in on this browser who comes by the network's name
//     gets their home page with no prompt (Supervisor e2e/home-signed-in.mjs);
//   - an app that did not make itself public still sends them to sign in;
//   - the page's call to action signs them up, in Home (it is the sign-in
//     for Home); at www they then get their home page, which shows first
//     on every visit;
//   - signing out of the browser brings the landing page back.
//
// SHOTS=<dir> also saves pictures of the landing page and of the case
// files, wide and narrow. Every step prints "ok" or "FAIL"; the first
// failure ends the run.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const S = "https";
const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `la${rand()}1`;
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const WWW = `${S}://www.${root}`;
const shots = process.env.SHOTS ?? "/tmp/landing-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const WIDE = { width: 1440, height: 900 };
const NARROW = { width: 390, height: 844 };
const browser = await chromium.launch({ executablePath: exe, headless: true });
const log = [];
const visited = [];
const asked = [];
// What a page says, asks for and is refused, kept for the step that is running.
const watch = async (context) => {
    // What the content policy refuses is told to the page; kept for refused().
    await context.addInitScript(() => {
        window.__refused = [];
        document.addEventListener("securitypolicyviolation", (e) =>
            window.__refused.push(`${e.violatedDirective} ${e.blockedURI}`),
        );
    });
    context.on("page", (page) => {
        page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
        page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
        page.on("request", (r) => asked.push(r.url()));
        page.on("response", (r) => {
            if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
        });
        page.on("framenavigated", (f) => f === page.mainFrame() && visited.push(f.url()));
    });
    return context;
};
const context = await watch(await browser.newContext({ viewport: WIDE }));
let page = await context.newPage();
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
        protocol: "ctap2",
        ctap2Version: "ctap2_1",
        transport: "internal",
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        hasPrf: true,
        hasLargeBlob: true,
        automaticPresenceSimulation: true,
    },
});

let passed = 0;
const step = async (label, fn) => {
    log.length = 0;
    visited.length = 0;
    asked.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 400));
        console.log("     visited: " + visited.join(" -> ").slice(0, 900));
        for (const l of log.slice(-20)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const T = 30000;
const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
const session = async () => (await (await context.request.get(`${WWW}/common/whoami`)).json()).account;
const errors = () => log.filter((l) => l.startsWith("[pageerror]") || l.startsWith("[console.error]") || l.startsWith("[http"));
/** What the content policy refused on the page showing. */
const refused = () => page.evaluate(() => window.__refused ?? []);
/** What was asked of a host that is not the network's. */
const outside = () =>
    asked.filter((u) => {
        if (!/^https?:/.test(u)) return false;
        const host = new URL(u).host;
        return host !== root && !host.endsWith(`.${root}`);
    });
/** Words as they show: one line, single spaces. */
const words = async (sel) => ((await page.locator(sel).first().innerText()) ?? "").replace(/\s+/g, " ").trim();
/** No error, nothing refused, nothing asked outside the network. */
const clean = async () => {
    check(errors().length === 0, `errors: ${errors().join(" | ")}`);
    const no = await refused();
    check(no.length === 0, `the content policy refused: ${no.join(" | ")}`);
    check(outside().length === 0, `asked of another host: ${outside().join(" ")}`);
};
const SIGN_IN = `${S}://supervisor.${root}/sign-in.html?`;

await step("a visitor gets the landing page at www: no sign-in page, no supervisor, no error", async () => {
    const started = Date.now();
    await page.goto(`${WWW}/`, { waitUntil: "load" });
    const took = Date.now() - started;
    check(new URL(page.url()).host === `www.${root}`, `sent to ${page.url()}`);
    check(await visible("#landing h1"), "the landing page is not showing");
    check(!(await visible("#home")), "the home page is showing to a visitor");
    await page.waitForTimeout(800);
    check(new URL(page.url()).host === `www.${root}`, `then sent to ${page.url()}`);
    // Of the supervisor only the small page that says whether this browser
    // is signed in: not the supervisor itself, its library or a plugin.
    const fromSupervisor = asked.filter((u) => new URL(u).host.startsWith("supervisor."));
    const heavy = fromSupervisor.filter((u) => {
        const p = new URL(u).pathname;
        return p === "/" || p.includes("common-lib") || p.endsWith(".wasm") || /\/assets\/(index|main|vendor)-/.test(p);
    });
    check(fromSupervisor.some((u) => u.endsWith("/signed-in.html")), "the page did not ask whether this browser is signed in");
    check(heavy.length === 0, `the supervisor was loaded for a visitor: ${heavy.join(" ")}`);
    await clean();
    check((await session()) === null, `the session says ${await session()}`);
    const href = await page.getAttribute("#landing [data-sign-in]", "href");
    check(href?.startsWith(SIGN_IN), `the call to action goes to ${href}`);
    // Its one script is the app's own file: none is written into the page
    // but the one that asks who the session is for.
    const scripts = await page.evaluate(() => [...document.scripts].map((s) => s.src || "inline"));
    check(scripts.filter((s) => s === "inline").length === 1, `scripts in the page: ${scripts.join(" ")}`);
    check((await page.locator("#landing [onclick], #landing iframe, #landing img[src^='http']").count()) === 0, "the landing page has a handler, a frame or a picture from elsewhere written into it");
    const requests = asked.filter((u) => !u.startsWith("data:")).length;
    return `${took} ms to load, ${requests} requests`;
});

await step("the landing page is a file of www's site in Files, with the policy of its _csp file word for word", async () => {
    const file = fs.readFileSync(new URL("../../site-settings/_csp", import.meta.url), "utf8").trimEnd();
    const reply = await context.request.get(`${WWW}/`);
    check(reply.status() === 200, `the front page answered ${reply.status()}`);
    const policy = reply.headers()["content-security-policy"];
    const expected = file.replaceAll("{{root}}", root);
    check(policy === expected, `the policy sent is not the file's:\n     sent: ${policy}\n     file: ${expected}`);
    // (Files says which folder it served; `sites` does not.)
    const folder = reply.headers()["psibase-site-version"];
    check(/^baf[a-z2-7]+$/.test(folder ?? ""), `not answered from a folder in Files: Psibase-Site-Version is ${folder}`);
    // The file is a setting of the site, not a page of it.
    const setting = await context.request.get(`${WWW}/_csp`);
    check(setting.status() === 404, `the policy file itself is served: ${setting.status()}`);
    return `folder ${folder.slice(0, 16)}…`;
});

await step("the host of the network's name is redirected to www, path and query kept, and the redirect is not kept", async () => {
    const name = process.env.NETWORK_NAME ?? "network";
    const NAMED = `${S}://${name}.${root}`;
    const reply = await context.request.get(`${NAMED}/signing.html?case=1`, { maxRedirects: 0 });
    const { location, "cache-control": kept } = reply.headers();
    check(location === `${WWW}/signing.html?case=1`, `${NAMED}/signing.html?case=1 answered ${reply.status()}, Location ${location}`);
    check(reply.status() === 307, `the redirect is ${reply.status()}: a browser may keep anything but a 307 that says not to`);
    check(kept === "no-store", `the redirect's Cache-Control is ${kept}`);
    // Followed by a browser: the landing page, at www's address.
    await page.goto(`${NAMED}/`, { waitUntil: "load" });
    await page.waitForSelector("#landing h1", { timeout: T });
    check(page.url() === `${WWW}/`, `the name's host arrived at ${page.url()}`);
    await clean();
    return `${reply.status()} ${kept} to ${location}`;
});

// Every part of the page, in the order it is read, with the heading it shows.
const PARTS = [
    ["#story", "h2", "Why Psinet"],
    ["#overview", "h2", "The whole app. On every node."],
    ["#signing-solution", "h2", "Your chat app can’t become your wallet."],
    ["#signing-solution", ".signing-sharing-head h3", "They ask. You decide."],
    ["#promises", "h2", "Build together. Move together."],
    ["#capabilities", "h2", "More than hosting."],
    ["#problem-bridge", "h2", "Why keep the screen with the app?"],
    ["#signing-evidence", "h2", "A contract can be correct. The screen can lie."],
    ["#comparison", "h2", "How Psinet compares."],
    ["#comparison", ".comparison-ipfs h3", "A saved page is not a living app."],
    ["#platform", "h2", "A nano server for every app."],
    ["#featured-apps", "h2", "Already running on Psinet."],
    [".closing", "h2", "Apps that belong to the people who use them."],
];

await step("the landing page shows every part with its heading, each arriving as it is scrolled to", async () => {
    const bar = await words("#landing nav");
    for (const entry of ["psinet", "Why Psinet", "Signing", "Competitors", "How it works", "Sign in"])
        check(bar.includes(entry), `the bar lacks "${entry}": ${bar}`);
    check((await words("#landing h1")) === "Psinet: the whole app on every node", `the page's heading is "${await words("#landing h1")}"`);
    const order = await page.evaluate(() => [...document.querySelectorAll("#landing main > section")].map((s) => (s.id ? `#${s.id}` : `.${s.className}`)));
    const expected = [...new Set(PARTS.map(([part]) => part))];
    check(order.join(" ") === expected.join(" "), `the parts are ${order.join(" ")}`);
    for (const [part, heading, text] of PARTS) {
        const at = page.locator(`#landing ${part} ${heading}`).first();
        await at.scrollIntoViewIfNeeded();
        check(await at.isVisible(), `${part} does not show its heading`);
        const shown = ((await at.innerText()) ?? "").replace(/\s+/g, " ").trim();
        check(shown === text, `${part} is headed "${shown}", not "${text}"`);
        // A part that arrives on scroll has arrived: it is not left faint.
        await page.waitForFunction(
            (el) => {
                const part = el.closest(".reveal");
                return !part || (part.classList.contains("visible") && getComputedStyle(part).opacity === "1");
            },
            await at.elementHandle(),
            { timeout: 5000 },
        );
    }
    const foot = await words("#landing > footer");
    check(foot.includes("Psinet · A complete app on the network"), `the foot of the page reads "${foot}"`);
    // The sources are plain links that open apart and tell the other site nothing.
    const sources = await page.locator('#landing a[href^="http"]:not([data-sign-in]):not([data-app-link])').evaluateAll((links) =>
        links.map((a) => ({ href: a.href, host: a.host, target: a.target, rel: a.rel })),
    );
    const away = sources.filter((a) => a.host !== root && !a.host.endsWith(`.${root}`));
    check(away.length >= 20, `only ${away.length} links to sources`);
    const loose = away.filter((a) => a.target !== "_blank" || !a.rel.includes("noopener") || !a.rel.includes("noreferrer"));
    check(loose.length === 0, `links that do not open apart: ${loose.map((a) => a.href).join(" ")}`);
    const pinned = away.filter((a) => /github\.com\/gofractally\/psibase\/blob\/[0-9a-f]{40}\//.test(a.href));
    check(pinned.length === 4, `${pinned.length} links into the project's code at a fixed commit`);
    await clean();
    return `${expected.length} parts, ${away.length} links to sources`;
});

await step("pictures of the landing page, wide and narrow", async () => {
    // Everything that arrives on scroll is brought in first.
    await page.evaluate(() => document.querySelectorAll("#landing .reveal").forEach((el) => el.classList.add("visible")));
    await page.evaluate(() => scrollTo(0, 0));
    await page.waitForTimeout(900);
    await page.screenshot({ path: `${shots}/landing-wide.png`, fullPage: true });
    await page.screenshot({ path: `${shots}/landing-hero.png` });
    await page.setViewportSize(NARROW);
    await page.waitForTimeout(300);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    await page.screenshot({ path: `${shots}/landing-narrow.png`, fullPage: true });
    // On a narrow screen the way in is still in the bar.
    check(await visible("#landing nav [data-sign-in]"), "the bar's Sign in does not show on a narrow screen");
    const bar = await page.locator("#landing nav").boundingBox();
    const signIn = await page.locator("#landing nav [data-sign-in]").boundingBox();
    check(signIn.x >= 0 && signIn.x + signIn.width <= NARROW.width && signIn.y >= bar.y && signIn.y + signIn.height <= bar.y + bar.height, `the bar's Sign in is at ${JSON.stringify(signIn)}`);
    await page.setViewportSize(WIDE);
    check(overflow <= 0, `the narrow page is ${overflow}px wider than the screen`);
    return shots;
});

// The stories, in a browser whose clock this script moves: they take turns
// every 14 seconds, which is not waited for.
const STORIES = [
    ["Full Stack", "The interface is the smart contract."],
    ["Many domains", "Decentralized interface for decentralized contracts."],
    ["Signing", "Your chat app can’t become your wallet."],
    ["Privacy", "Practical privacy."],
    ["Viral", "Go viral, not bankrupt."],
    ["Beloved apps", "New life for beloved apps."],
    ["Secure Integration", "Use the feature. Don’t inherit the code."],
];
const storyPage = async (options) => {
    const timed = await watch(await browser.newContext({ viewport: WIDE, ...options }));
    const visitor = page;
    page = await timed.newPage();
    await page.clock.install();
    await page.goto(`${WWW}/`, { waitUntil: "load" });
    await page.waitForSelector("#landing #story .story-slide.is-active");
    return async () => {
        await timed.close();
        page = visitor;
    };
};
/** The story showing: the one slide that is not hidden, and the tab marked as chosen. */
const story = async () => {
    const showing = await page.locator("#story .story-slide:visible h3").evaluateAll((all) => all.map((h) => h.innerText.replace(/\s+/g, " ").trim()));
    check(showing.length === 1, `${showing.length} stories show at once: ${showing.join(" | ")}`);
    const tab = await page.locator('#story .story-tab[aria-selected="true"]').evaluateAll((all) => all.map((t) => t.innerText.trim()));
    check(tab.length === 1, `${tab.length} tabs are marked as chosen`);
    const at = STORIES.findIndex(([name, title]) => name === tab[0] && title === showing[0]);
    check(at >= 0, `the story "${showing[0]}" shows under the tab "${tab[0]}"`);
    return at;
};
const pauseReads = () => words("#pause-story");
const turning = () => page.locator("#story .story-progress").evaluate((bar) => bar.classList.contains("playing"));

await step("the stories take turns, stand still when paused and go on when played", async () => {
    const done = await storyPage({});
    try {
        check((await story()) === 0, `the first story showing is ${await story()}`);
        check((await pauseReads()) === "Pause" && (await turning()), `at first the button reads "${await pauseReads()}"`);
        check((await page.locator("#story .story-tab").count()) === 7 && (await page.locator("#story .story-slide").count()) === 7, "there are not seven stories");
        // It moves by itself.
        await page.clock.fastForward(13000);
        check((await story()) === 0, "the story changed before its turn was over");
        await page.clock.fastForward(1500);
        check((await story()) === 1, `after one turn the story showing is ${await story()}`);
        // Paused: it stays, however long.
        await page.click("#pause-story");
        check((await pauseReads()) === "Play", `paused, the button reads "${await pauseReads()}"`);
        check((await page.getAttribute("#pause-story", "aria-pressed")) === "true" && !(await turning()), "paused, the button is not marked pressed or the bar still runs");
        await page.clock.fastForward(60000);
        check((await story()) === 1, `paused for a minute, the story showing is ${await story()}`);
        // Played: it goes on.
        await page.click("#pause-story");
        check((await pauseReads()) === "Pause" && (await turning()), `played, the button reads "${await pauseReads()}"`);
        check((await page.getAttribute("#pause-story", "aria-pressed")) === "false", "played, the button is still marked pressed");
        await page.clock.fastForward(14500);
        check((await story()) === 2, `played for one turn, the story showing is ${await story()}`);
        // By hand: Next, Previous, a tab; each says which story it is for a screen reader.
        await page.click("#next-story");
        check((await story()) === 3, `Next showed story ${await story()}`);
        check((await words("#story-announcement")) === "Practical privacy", `Next announced "${await words("#story-announcement")}"`);
        // The reader's hand is in the stories: they wait for it.
        check((await pauseReads()) === "Play", "the stories did not wait while the reader was in them");
        await page.clock.fastForward(30000);
        check((await story()) === 3, "the story changed while the reader was in the stories");
        await page.click("#prev-story");
        check((await story()) === 2, `Previous showed story ${await story()}`);
        for (const [at, [name]] of STORIES.entries()) {
            await page.click(`#story .story-tab:has-text("${name}")`);
            check((await story()) === at, `the tab "${name}" showed story ${await story()}`);
        }
        await page.keyboard.press("ArrowLeft");
        check((await story()) === 5, `the left arrow showed story ${await story()}`);
        await page.locator("#story .story-slide:visible").screenshot({ path: `${shots}/landing-story.png` });
        await clean();
    } finally {
        await done();
    }
});

await step("for someone who asked for less motion the stories do not turn by themselves, and nothing waits to slide in", async () => {
    const done = await storyPage({ reducedMotion: "reduce" });
    try {
        check((await story()) === 0, `the first story showing is ${await story()}`);
        check(!(await turning()), "the bar runs");
        await page.clock.fastForward(60000);
        check((await story()) === 0, `after a minute the story showing is ${await story()}`);
        await page.click("#next-story");
        check((await story()) === 1, `Next showed story ${await story()}`);
        const faint = await page.locator("#landing .reveal").evaluateAll((all) => all.filter((el) => getComputedStyle(el).opacity !== "1").length);
        check(faint === 0, `${faint} parts wait to arrive`);
        await clean();
    } finally {
        await done();
    }
});

await step("the permission example: each app's question takes Allow once, Until revoked, Revoke access and Deny", async () => {
    await page.goto(`${WWW}/`, { waitUntil: "load" });
    await page.locator("#landing .signing-demo").scrollIntoViewIfNeeded();
    const ANSWERS = [
        ["Allow once", "Allowed for one read. No other access.", false],
        ["Until revoked", "Allowed until revoked. Read-only access.", true],
        ["Deny", "Denied. No data shared.", false],
    ];
    const APPS = [
        ["Exchange", ["Let Exchange see your token balances?"]],
        ["Chat", ["Let Chat see selected contacts?", "Let Chat use your name and photo?"]],
    ];
    let answered = 0;
    for (const [app, questions] of APPS) {
        await page.click(`#landing .signing-demo-tab:has-text("${app}")`);
        check((await page.getAttribute(`#landing .signing-demo-tab:has-text("${app}")`, "aria-selected")) === "true", `the tab ${app} is not marked as chosen`);
        const shown = await page.locator("#landing .signing-demo-panel:visible").count();
        check(shown === 1, `${shown} examples show at once`);
        const grants = page.locator("#landing .signing-demo-panel:visible .signing-grant");
        check((await grants.count()) === questions.length, `${app} asks ${await grants.count()} questions`);
        for (const [i, question] of questions.entries()) {
            const grant = grants.nth(i);
            const status = async () => ((await grant.locator(".signing-grant-status").innerText()) ?? "").trim();
            const pressed = () => grant.locator('[data-grant][aria-pressed="true"]').evaluateAll((all) => all.map((b) => b.innerText.trim()));
            const revoke = grant.getByRole("button", { name: "Revoke access" });
            check(((await grant.locator("h4").innerText()) ?? "").trim() === question, `${app} asks "${await grant.locator("h4").innerText()}"`);
            check((await status()) === "No permission granted.", `before any answer ${app} says "${await status()}"`);
            check(!(await revoke.isVisible()), "Revoke access shows before anything was allowed");
            for (const [button, says, revocable] of ANSWERS) {
                await grant.getByRole("button", { name: button, exact: true }).click();
                check((await status()) === says, `${app}, ${button}: "${await status()}"`);
                check((await pressed()).join() === button, `${app}, ${button}: pressed is ${await pressed()}`);
                check((await revoke.isVisible()) === revocable, `${app}, ${button}: Revoke access ${revocable ? "does not show" : "shows"}`);
                answered++;
            }
            // Revoke access: offered only for what was allowed until revoked.
            await grant.getByRole("button", { name: "Until revoked", exact: true }).click();
            await revoke.click();
            check((await status()) === "Revoked. No data shared.", `${app}, Revoke access: "${await status()}"`);
            check((await pressed()).length === 0 && !(await revoke.isVisible()), `${app}, Revoke access: a button is still pressed or Revoke still shows`);
            answered++;
        }
        // One question's answer is not another's.
        if (questions.length > 1) {
            await grants.nth(0).getByRole("button", { name: "Deny", exact: true }).click();
            const other = ((await grants.nth(1).locator(".signing-grant-status").innerText()) ?? "").trim();
            check(other === "Revoked. No data shared.", `answering one question changed the other: "${other}"`);
        }
    }
    await page.locator("#landing .signing-demo").screenshot({ path: `${shots}/landing-permission.png` });
    // The example changed the picture and nothing else: nothing was asked of the node.
    const since = asked.filter((u) => !/\/(common\/|assets\/|signed-in\.html)|^data:/.test(u) && new URL(u).pathname !== "/");
    check(since.length === 0, `the example asked for ${since.join(" ")}`);
    await clean();
    return `${answered} answers`;
});

await step("the featured apps lead to the apps", async () => {
    await page.goto(`${WWW}/`, { waitUntil: "load" });
    const apps = await page.locator("#landing #featured-apps [data-app-link]").evaluateAll((links) =>
        links.map((a) => ({ app: a.dataset.appLink, href: a.href, name: a.querySelector("h3").innerText.trim(), host: a.querySelector("small").innerText.trim() })),
    );
    const expected = [
        ["exchange", "Exchange"],
        ["tokens", "Wallet"],
        ["bitcoin", "Bitcoin"],
        ["ethbridge", "Ethereum bridge"],
    ];
    check(apps.length === expected.length, `${apps.length} featured apps`);
    const name = root.replace(/:\d+$/, "");
    for (const [i, [app, title]] of expected.entries()) {
        check(apps[i].app === app && apps[i].name === title, `featured app ${i} is ${apps[i].app} "${apps[i].name}"`);
        check(apps[i].href === `${S}://${app}.${root}/`, `${title} leads to ${apps[i].href}`);
        check(apps[i].host === `${app}.${name}`, `${title} says it is at "${apps[i].host}"`);
    }
    await page.locator("#landing #featured-apps").scrollIntoViewIfNeeded();
    await page.locator("#landing #featured-apps").screenshot({ path: `${shots}/landing-apps.png` });
    await clean();
    // Pressed: the wallet's own host (which asks a visitor to sign in).
    await page.click('#landing [data-app-link="tokens"]');
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    check(visited.some((u) => new URL(u).host === `tokens.${root}`) || page.url().includes("app=tokens"), `Wallet led to ${visited.join(" -> ")}`);
});

await step("the signing case files open from the landing page, show every part, fetch nothing from elsewhere and lead back", async () => {
    await page.goto(`${WWW}/`, { waitUntil: "networkidle" });
    await page.click('#landing #signing-evidence a:has-text("Read the cross-chain case files")');
    await page.waitForSelector("header.hero h1", { timeout: T });
    check(page.url() === `${WWW}/signing.html`, `it opened ${page.url()}`);
    check((await words("header.hero h1")) === "One contract. Many interfaces. Which one do you trust?", `it is headed "${await words("header.hero h1")}"`);
    const headings = await page.locator("main section h2").evaluateAll((all) => all.map((h) => h.innerText.replace(/\s+/g, " ").trim()));
    const expected = [
        "Who is speaking for the contract?",
        "Different chains. The same broken handoff.",
        "This is bigger than one wallet or VM.",
        "Let the app explain itself. Make that explanation accountable.",
        "Why these prompts look ordinary.",
        "The interface should answer for the request.",
    ];
    check(headings.join(" | ") === expected.join(" | "), `its parts are headed ${headings.join(" | ")}`);
    check((await page.locator("article.incident").count()) === 7, `${await page.locator("article.incident").count()} case files`);
    // The other publishers' pictures are not fetched: each is a link to where it is.
    check((await page.locator("img").count()) === 0, "the page has a picture from elsewhere written into it");
    const absent = await page.locator("a.screen-image .screen-absent").evaluateAll((all) => all.map((el) => el.closest("a").href));
    check(absent.length === 4 && absent.every((href) => /^https:\/\//.test(href)), `the pictures' places: ${absent.join(" ")}`);
    const links = await page.locator('a[href^="http"]').evaluateAll((all) => all.filter((a) => a.host !== location.host).map((a) => ({ href: a.href, target: a.target, rel: a.rel })));
    const loose = links.filter((a) => a.target !== "_blank" || !a.rel.includes("noopener") || !a.rel.includes("noreferrer"));
    check(links.length >= 25 && loose.length === 0, `${links.length} links to sources, ${loose.length} that do not open apart`);
    // How far the reader is: the line under the bar grows on the way down.
    const line = () => page.locator("#reading-progress").evaluate((el) => el.getBoundingClientRect().width);
    check((await line()) === 0, `at the top the line is ${await line()}px`);
    await page.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: "instant" }));
    await page.waitForFunction(() => document.getElementById("reading-progress").getBoundingClientRect().width > innerWidth - 2);
    await page.evaluate(() => scrollTo({ top: 0, behavior: "instant" }));
    await page.waitForTimeout(500);
    const scripts = await page.evaluate(() => [...document.scripts].map((s) => s.src || "inline"));
    check(scripts.length === 1 && scripts[0].startsWith(`${WWW}/assets/`), `its scripts: ${scripts.join(" ")}`);
    // A page for anyone, with nothing to ask: its file and its script.
    // (What the landing page had asked for before the link was pressed is not this page's.)
    const fetched = asked.slice(asked.indexOf(`${WWW}/signing.html`)).filter((u) => !u.startsWith("data:")).map((u) => new URL(u).pathname);
    check(fetched.length === 2 && fetched[0] === "/signing.html" && fetched[1].startsWith("/assets/signing-"), `it asked for ${fetched.join(" ")}`);
    await clean();
    await page.screenshot({ path: `${shots}/signing-wide.png`, fullPage: true });
    await page.setViewportSize(NARROW);
    await page.waitForTimeout(300);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    await page.screenshot({ path: `${shots}/signing-narrow.png`, fullPage: true });
    await page.setViewportSize(WIDE);
    check(overflow <= 0, `the narrow page is ${overflow}px wider than the screen`);
    // Back, three ways: the name, "Homepage", and the closing's button.
    const back = [
        ["nav a.back", "/#signing-evidence", "#landing #signing-evidence h2"],
        ["nav a.brand", "/#top", "#landing h1"],
        [".closing a.button", "/#story", "#landing #story .story-slide.is-active h3"],
    ];
    for (const [link, where, shows] of back) {
        if (!page.url().endsWith("/signing.html")) await page.goto(`${WWW}/signing.html`, { waitUntil: "load" });
        await page.click(link);
        await page.waitForSelector(shows, { state: "visible", timeout: T });
        check(page.url() === `${WWW}${where}`, `${link} led to ${page.url()}`);
        check(await visible("#landing h1"), `${link}: the landing page is not showing`);
    }
    return `${links.length} links to sources`;
});

await step("the network's bare name arrives at the landing page", async () => {
    await page.goto(`${S}://${root}/`);
    await page.waitForSelector("#landing h1", { timeout: T });
    check(new URL(page.url()).host === `www.${root}`, `it arrived at ${page.url()}`);
});

await step("an app that did not make itself public still sends a visitor to sign in", async () => {
    // The first answer to the visit, before the browser follows anything:
    // the entering page on the app's OWN host (it holds the vault's frame
    // and goes on to sign-in from there), not sign-in directly. The http
    // service sends it only if it finds the vault's entering frame, which
    // is a compressed file of the vault's site in Files.
    const firstAnswers = [];
    const seen = (r) => {
        const url = new URL(r.url());
        if (url.host === `tokens.${root}` && url.pathname === "/") firstAnswers.push([r.status(), r.headers().location]);
    };
    page.on("response", seen);
    await page.goto(`${S}://tokens.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    page.off("response", seen);
    check(
        firstAnswers.length > 0 && firstAnswers[0][0] === 302 && firstAnswers[0][1] === "/common/enter?path=/",
        `the visit was first answered ${JSON.stringify(firstAnswers[0])}, not sent to /common/enter?path=/`,
    );
    check(page.url().includes("/sign-in.html?app=tokens"), `it arrived at ${page.url()}`);
});

// Where the page offers the way in: the bar, the hero, the closing.
const WAYS_IN = [
    ["the bar", "#landing nav", ["Sign in"]],
    ["the hero", "#landing .lp-hero", ["Create your account", "Sign in"]],
    ["the closing", "#landing .closing", ["Create your account", "Sign in"]],
];

await step("Sign in and Create your account lead to sign-in FOR HOME from the bar, the hero and the closing", async () => {
    await page.goto(`${WWW}/`, { waitUntil: "load" });
    const every = await page.locator("#landing [data-sign-in]").count();
    check(every === 5, `${every} links to sign in`);
    let pressed = 0;
    for (const [place, within, names] of WAYS_IN)
        for (const name of names) {
            if (new URL(page.url()).host !== `www.${root}`) await page.goto(`${WWW}/`, { waitUntil: "load" });
            const link = page.locator(within).getByRole("link", { name, exact: true });
            check((await link.count()) === 1, `${place} has ${await link.count()} links named "${name}"`);
            await link.scrollIntoViewIfNeeded();
            check(await link.isVisible(), `${place}: "${name}" does not show`);
            const href = await link.getAttribute("href");
            check(href?.startsWith(SIGN_IN) && href.includes("app=home"), `${place}: "${name}" goes to ${href}`);
            await link.click();
            await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
            check(page.url().startsWith(SIGN_IN) && page.url().includes("app=home"), `${place}: "${name}" led to ${page.url()}`);
            pressed++;
        }
    check((await session()) === null, `the session says ${await session()}`);
    return `${pressed} links pressed`;
});

// (THE CALL TO ACTION IS THE SIGN-IN FOR HOME: the sign-up ends in Home. www's own signed-in view, which the steps
// from here hold, is still reached by a visit to www from a browser that is signed in: the account module enters www
// as them, and `carryOn` goes there, `host`. THAT VIEW IS DUE TO BE CUT, and these steps with it.)
await step(`the bar's "Sign in" signs ${A} up, in Home; at www they then get their home page`, async () => {
    await page.goto(`${WWW}/`);
    // (The control pressed is in the window as the page loads, nothing scrolled: THE BAR'S "Sign in". The hero's two
    // buttons are further down the page than a window of 900 is tall; they are held by the step before this one.)
    const box = await page.locator("#landing nav [data-sign-in]").first().boundingBox();
    const size = page.viewportSize();
    check(box && (await page.evaluate(() => window.scrollY)) === 0 && box.x >= 0 && box.y >= 0 && box.x + box.width <= size.width && box.y + box.height <= size.height, `the bar's "Sign in" is at ${JSON.stringify(box)}: not in the window without scrolling`);
    await page.click("#landing nav [data-sign-in]");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    // A first account (gofractally/psibase#2532: every new account enters
    // by an invite): the provider's button, the sign-up service's page, the
    // invite's own page where the name is chosen, the vault's window where
    // the passkey is made, Home, and back here (Supervisor
    // e2e/signup-steps.mjs). The visitor's page is the vault's window from
    // there on: the passkey is that window's.
    await page.click("#start-providers button >> nth=0");
    const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true, handle: A };
    await carryOn(visitor, A, { host: `www.${root}` });
    page = visitor.page;
    await page.waitForSelector("#home #account-button", { timeout: T });
    check(!(await visible("#landing")), "the landing page is still showing");
    check((await session()) === A, `the session says ${await session()}`);
    const who = await page.getAttribute("#account-button", "data-user");
    check(who === A, `the home page's account is ${who}`);
    // The account menu: who, and the entries every app's menu has.
    await page.click("#account-button");
    const menu = (await page.locator("#account-menu").innerText()).replace(/\s+/g, " ");
    for (const entry of [A, `@${A}`, "Profile", "Accounts & keys", "Theme", "Switch account", "Log out"])
        check(menu.includes(entry), `the account menu lacks "${entry}": ${menu}`);
    await page.click('#account-menu [data-theme-choice="dark"]');
    check((await page.evaluate(() => document.documentElement.dataset.theme)) === "dark", "choosing Dark did not set the theme");
    await page.waitForTimeout(300); // the menu has faded in
    await page.screenshot({ path: `${shots}/home-menu.png` });
    await page.click('#account-menu [data-theme-choice="system"]');
    await page.keyboard.press("Escape");
    check((await page.locator("#account-menu").count()) === 0, "Escape did not close the menu");
    await page.waitForTimeout(1500);
    await page.screenshot({ path: `${shots}/home-signed-in.png`, fullPage: true });
});

// The apps the landing page offers someone signed in: its plugin asks www's
// own query, `installed`, about each candidate. APPS: those expected, in
// order (default: every candidate, on a chain booted with DevDefault).
// `profiles` still keeps its site in `sites`; the others, and www itself,
// in Files: the query sees both.
await step("the home page shows a tile for each of the network's apps that is installed, wherever its site is kept", async () => {
    const expected = (process.env.APPS ?? "ipfs,favor,exchange,contacts,profiles,vserver,cli").split(",").filter(Boolean);
    await page.goto(`${WWW}/`);
    await page.waitForSelector("#home [data-network-app]", { timeout: T });
    await page.waitForTimeout(500);
    const tiles = await page.locator("#home [data-network-app]").evaluateAll((all) => all.map((a) => [a.getAttribute("data-network-app"), a.href]));
    check(JSON.stringify(tiles.map(([app]) => app)) === JSON.stringify(expected), `tiles: ${tiles.map(([app]) => app)}`);
    for (const [app, href] of tiles) check(href === `${S}://${app}.${root}/`, `${app} leads to ${href}`);
    return tiles.map(([app]) => app).join(", ");
});

await step("the next visit shows the home page first, not the landing page", async () => {
    await page.goto(`${WWW}/`, { waitUntil: "commit" });
    await page.waitForSelector("#home", { state: "visible", timeout: T });
    const first = await page.evaluate(() => document.documentElement.dataset.view);
    check(first === "home", `the first view was ${first}`);
    check(!(await visible("#landing")), "the landing page showed");
});

await step("Log out in the account menu ends at the landing page, not at a request to sign in", async () => {
    await page.goto(`${WWW}/`);
    await page.click("#account-button");
    await page.click('#account-menu .menu-item:has-text("Log out")');
    await page.waitForSelector("#landing h1", { state: "visible", timeout: T });
    await page.waitForTimeout(1200);
    check(new URL(page.url()).host === `www.${root}`, `it ended at ${page.url()}`);
    check(await visible("#landing h1"), "the landing page is not showing");
    check((await session()) === null, `the session still says ${await session()}`);
});

await step("signing in again from the landing page needs no passkey and ends IN HOME as them: the browser is still signed in", async () => {
    await page.locator("#landing .lp-hero").getByRole("link", { name: "Sign in", exact: true }).click();
    const end = Date.now() + T;
    const inHome = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === A;
    while (!(await inHome())) {
        if (Date.now() > end) throw new Error(`still at ${page.url()}`);
        check(new URL(page.url()).host !== `vault.${root}` || !(await visible("#act:not([hidden])")), "the vault's page asks for the passkey");
        if (await visible(`#acct-list button:has-text("${A}")`)) await page.click(`#acct-list button:has-text("${A}")`);
        await page.waitForTimeout(300);
    }
});

await step("signing out of the browser brings the landing page back", async () => {
    await page.goto(`${S}://supervisor.${root}/sign-in.html?step=manage&app=www&path=/`);
    await page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await page.click("#btn-forget");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    check((await session()) === null, `the session still says ${await session()}`);
    await page.goto(`${WWW}/`);
    await page.waitForSelector("#landing h1", { state: "visible", timeout: T });
    await page.waitForTimeout(800);
    check(new URL(page.url()).host === `www.${root}`, `sent to ${page.url()}`);
    check(await visible("#landing h1"), "the landing page is not showing");
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
