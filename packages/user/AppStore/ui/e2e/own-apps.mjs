// The network's own apps that are installed as packages (the Terminal `cli`,
// Files `ipfs`, Profile `profiles`), in a real browser, as a first-time
// user (gofractally/psibase#2524): each has a card under the store's "All
// apps"; each opens AT ITS OWN ADDRESS and INSIDE THE DOCK and works there
// (the Terminal runs a command, Files lists a folder, Profile shows its
// form and saves); no page or frame reports a content-policy violation;
// and how long each page takes to come up, with and without the browser's
// cache. What is asserted is what the pages show.
//
//   node own-apps.mjs <port>
//   env: PSIBASE_HOST, NODE_EXTRA_CA_CERTS, SHOTS (screenshots, and
//        headers.json: what each of the three hosts answered with)
//
// The chain: ../../live/own-apps-chain.sh boots it, installs the store and
// lists the three from ../../listings/. Beside this file:
// packages/user/Home/ui/e2e/lib.mjs, and node_modules/playwright-core.
// Every step prints "ok" or "FAIL"; a failure does not end the run, so one
// run says everything that is wrong.
import fs from "node:fs";
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const OWN = [
    ["cli", "Terminal"],
    ["ipfs", "Files"],
    ["profiles", "Profile"],
];
const STORE = originOf("appstore");
const A = `oa${rand()}`;
const NAME = "Olive of the Walk";
const NOTES = "notes of the walk\n".repeat(40);

const p = await person({ width: 1280, height: 900 });
const { page, context } = p;
await context.grantPermissions(["clipboard-read", "clipboard-write"]);
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});
const hostIs = (app) => new URL(page.url()).host === `${app}.${root}`;
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) throw new Error(`waited for ${what}`);
        await page.waitForTimeout(150);
    }
};

// WHAT A CONTENT POLICY STOPPED, in any page or frame of this browser: the
// browser's own console line, and the event the document gets.
const violations = [];
await context.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (e) => console.error(`CSP-VIOLATION ${location.host}: ${e.violatedDirective} blocked ${e.blockedURI}`));
});
page.on("console", (m) => {
    const text = m.text();
    if (/CSP-VIOLATION|Content Security Policy|Refused to (load|execute|apply|frame|connect|create|run)/i.test(text)) violations.push(text.slice(0, 300));
});
const noViolations = (since) => {
    const said = violations.slice(since);
    check(said.length === 0, `a content policy stopped something: ${said.join(" | ")}`);
};

// WHAT EACH OF THE THREE HOSTS ANSWERED WITH: the headers that differ between the two stores.
const answers = [];
page.on("response", (r) => {
    const url = new URL(r.url());
    const app = OWN.map(([app]) => app).find((app) => url.host === `${app}.${root}`);
    if (!app || r.request().method() !== "GET" || url.pathname.startsWith("/common/")) return;
    const h = r.headers();
    answers.push({
        app,
        path: url.pathname,
        status: r.status(),
        framed: r.frame() !== page.mainFrame(),
        "content-type": h["content-type"],
        "content-security-policy": h["content-security-policy"],
        "cache-control": h["cache-control"],
        "content-encoding": h["content-encoding"],
        "content-length": h["content-length"],
        etag: h["etag"],
        "psibase-site-version": h["psibase-site-version"],
    });
});

const cdp = await context.newCDPSession(page);
await cdp.send("Network.enable");
/** How long `url` takes from the request to `ready` in the page, in ms; `cold`: nothing taken from the browser's cache. */
const timed = async (url, ready, cold) => {
    await cdp.send("Network.setCacheDisabled", { cacheDisabled: cold });
    await page.goto("about:blank");
    const start = Date.now();
    await page.goto(url);
    await page.waitForFunction(ready, null, { timeout: T, polling: 25 });
    const took = Date.now() - start;
    const bytes = await page.evaluate(() => performance.getEntriesByType("resource").concat(performance.getEntriesByType("navigation")).reduce((sum, e) => sum + (e.transferSize || 0), 0));
    await cdp.send("Network.setCacheDisabled", { cacheDisabled: false });
    return { took, bytes };
};
const loads = {};
const measure = async (app, url, ready) => {
    const cold = await timed(url, ready, true);
    const warm = await timed(url, ready, false);
    loads[app] = { cold: cold.took, coldBytes: cold.bytes, warm: warm.took, warmBytes: warm.bytes };
    return `comes up in ${cold.took} ms with nothing kept (${cold.bytes} bytes over the wire), ${warm.took} ms with the browser's cache (${warm.bytes} bytes)`;
};

// ---- what "works" is, for each of the three, in a page or in a frame ----

const terminalText = (scope) => scope.evaluate(() => window.__cli?.text() ?? "");
const terminalShows = (scope, ok, why) =>
    until(`the terminal to show ${why}`, async () => {
        const text = await terminalText(scope);
        return ok(text) ? text : undefined;
    }).catch(async (e) => {
        throw new Error(`${e.message}:\n${await terminalText(scope).catch(() => "")}`);
    });
/** The Terminal runs a command: the Profile app's card is chosen by its number, and its text screen comes up as this account. */
const terminalWorks = async (scope) => {
    const landing = await terminalShows(scope, (t) => t.split("\n")[0].includes(A) && /Your apps/.test(t), "its landing screen as this account");
    const card = /(\d+) {2}Profile/.exec(landing)?.[1];
    check(card, `the landing screen has no card for Profile:\n${landing}`);
    await scope.locator("#terminal").click();
    await page.keyboard.type(card);
    const profile = await terminalShows(scope, (t) => t.split("\n")[0].includes("clpsi  profiles"), "the Profile app's screen");
    await page.keyboard.press("F1");
    await terminalShows(scope, (t) => t.split("\n")[0].includes("clpsi  www"), "the landing screen again");
    return `the card ${card} opened "${profile.split("\n")[0].trim().replace(/\s+/g, " ")}"`;
};
const fileRows = (scope) => scope.locator('[data-testid="file-row"]').evaluateAll((list) => list.map((el) => el.dataset.name));
/** Files lists the account's own files; `make`: a folder is made first, by its name typed in place. */
const filesWork = async (scope, make) => {
    await scope.locator('[data-testid="path"]').waitFor({ timeout: T });
    check(/Your files/.test(await scope.locator('[data-testid="path"]').innerText()), "the path line does not say Your files");
    if (make) {
        await scope.locator('[data-testid="new-folder"]').click();
        await scope.locator('[data-testid="name-field"]').fill("docs");
        await scope.locator('[data-testid="name-field"]').press("Enter");
    }
    await until("the folder docs in the list", async () => (await fileRows(scope)).includes("docs"));
    check((await scope.locator('[data-testid="file-row"][data-name="docs"]').getAttribute("data-kind")) === "folder", "docs is not listed as a folder");
    if (make) {
        // A file is uploaded (asked about first), listed, and shared by a link that answers with its bytes.
        await scope.locator('[data-testid="files-input"]').setInputFiles([{ name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from(NOTES) }]);
        await scope.locator('[data-testid="upload-dialog"]').waitFor({ timeout: T });
        await until("the upload's estimate", async () => !(await scope.locator('[data-testid="confirm-upload"]').isDisabled()));
        await scope.locator('[data-testid="confirm-upload"]').click();
        await until("notes.txt in the list", async () => (await fileRows(scope)).includes("notes.txt"));
        await scope.locator('[data-testid="file-row"][data-name="notes.txt"] [data-testid="row-menu"]').click();
        await scope.locator('[role="menuitem"][data-action="link"]').click();
        await until("the row to say the link was copied", async () => /Link copied\.$/.test(await scope.locator('[data-name="notes.txt"] [data-testid="row-note"]').textContent()));
        const link = await page.evaluate(() => navigator.clipboard.readText());
        check(link === `${originOf("ipfs")}/@${A}/notes.txt`, `the link is ${link}`);
        const got = await page.evaluate((link) => fetch(link).then((r) => r.text()), link);
        check(got === NOTES, `the link answers with ${got.length} bytes that are not the file`);
    }
    await until("notes.txt in the list", async () => (await fileRows(scope)).includes("notes.txt"));
    return `lists ${(await fileRows(scope)).join(", ")}${make ? "; notes.txt uploaded and its link answers with its bytes" : ""}`;
};
/** Profile shows its form as this account; `save`: a name is saved and is there after the page is loaded again. */
const profileWorks = async (scope, save) => {
    await scope.locator("#display-name").waitFor({ timeout: T });
    await until("the form to be this account's", async () => (await scope.locator("#who").textContent()) === `@${A}` && !(await scope.locator("#display-name").isDisabled()));
    if (save) {
        await scope.locator("#display-name").fill(NAME);
        await scope.locator("#bio").fill("walked");
        await scope.locator("#save").click();
        await until("the save to end", async () => /Saved|Not saved/.test(await scope.locator("#save-status").textContent()));
        check((await scope.locator("#save-status").textContent()) === "Saved", `the page says "${await scope.locator("#save-status").textContent()}"`);
    } else {
        await until("the saved name in the form", async () => (await scope.locator("#display-name").inputValue()) === NAME);
    }
    return `the form of @${A}${save ? ", saved" : `, with "${NAME}"`}`;
};
const READY = {
    cli: () => window.__cli?.ready === true && /Your apps/.test(window.__cli.text()),
    ipfs: () => !!document.querySelector('[data-testid="path"]') && !!(document.querySelector('[data-testid="file-row"]') || document.querySelector('[data-testid="empty"]')),
    profiles: () => !!document.getElementById("display-name") && !document.getElementById("display-name").disabled && document.getElementById("who")?.textContent !== "Connecting",
};
const WORKS = { cli: (scope) => terminalWorks(scope), ipfs: filesWork, profiles: profileWorks };

// ---- the walk -------------------------------------------------------------

await step(p, `${A} makes an account at the network's landing page`, async () => {
    await signUpAtWww(p, A);
});

await step(
    p,
    'the App Store, "All apps": a card each for Terminal, Files and Profile',
    async () => {
        await page.goto(`${STORE}/`);
        await carryOn(p, A, async () => hostIs("appstore") && (await page.locator('[data-testid="whoami"]').innerText().catch(() => "")) === A, 90000);
        await until("the store's front page", async () => (await page.locator('[data-testid="app-card"]').count()) > 0 || (await page.locator('[data-testid="no-apps"]').count()) > 0);
        await page.waitForTimeout(1500);
        const cards = await page.locator('[data-testid="app-card"]').evaluateAll((list) => list.map((el) => `${el.dataset.app}: ${el.querySelector("h3, [data-testid='card-name']")?.textContent ?? el.textContent.trim().slice(0, 30)}`));
        await shot("1-store-all-apps");
        for (const [app, title] of OWN) {
            const card = page.locator(`[data-testid="app-card"][data-app="${app}"]`);
            check((await card.count()) === 1, `"All apps" has no card for ${title} (${app}); it shows: ${cards.join(" | ") || "nothing"}`);
            check((await card.innerText()).includes(title), `the card of ${app} does not say ${title}: ${(await card.innerText()).replace(/\s+/g, " ")}`);
        }
        // Found by the account's name as well as by the title.
        await page.fill('[data-testid="search"]', "cli");
        await until("the Terminal for 'cli'", async () => (await page.locator('[data-testid="app-card"][data-app="cli"]').count()) === 1 && (await page.locator('[data-testid="app-card"]').count()) === 1);
        await page.fill('[data-testid="search"]', "");
        return cards.join(" | ");
    },
    false,
);

await step(
    p,
    "the Terminal's page in the store, and Add app: it is in this account's dock from then on (Files and Profile are on every dock)",
    async () => {
        await page.goto(`${STORE}/app/cli`);
        await page.waitForSelector('[data-testid="app-page"], [data-testid="not-in-store"]', { timeout: T });
        check((await page.locator('[data-testid="app-page"]').count()) === 1, "the store has no page for the Terminal");
        const said = (await page.locator('[data-testid="app-page"]').innerText()).replace(/\s+/g, " ");
        check(said.includes("Terminal") && said.includes("@cli"), `the page says "${said.slice(0, 200)}"`);
        const icon = page.locator('[data-testid="app-page"] img').first();
        await until("the Terminal's icon to load", async () => icon.evaluate((img) => img.complete && img.naturalWidth > 0));
        if ((await page.locator('[data-testid="in-dock"]').count()) === 0) {
            await page.click('[data-testid="add-app"]');
            await page.waitForSelector('[data-testid="in-dock"]', { timeout: T });
        }
        await shot("1-store-terminal-added");
        return said.slice(0, 120);
    },
    false,
);

for (const [app, title] of OWN) {
    await step(
        p,
        `${title} at its own address (${app}.${root}): it opens, works, and no content policy stops anything`,
        async () => {
            const since = violations.length;
            await page.goto(`${originOf(app)}/`);
            if (app === "cli") {
                // The terminal's page is open to a visitor: it shows the landing screen as nobody, and "Sign in" is its first row.
                await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
                const text = await terminalShows(page, (t) => /Your apps|Sign in/.test(t), "its landing screen");
                if (!text.split("\n")[0].includes(A)) {
                    await page.locator("#terminal").click();
                    await page.keyboard.press("Enter");
                    await page.waitForURL((u) => u.host !== `cli.${root}`, { timeout: T });
                }
            }
            await carryOn(p, A, async () => hostIs(app) && (await page.evaluate(READY[app])), 90000);
            const did = await WORKS[app](page, true);
            await shot(`2-${app}-own-address`);
            const load = await measure(app, page.url(), READY[app]);
            noViolations(since);
            return `${did}; ${load}`;
        },
        false,
    );
}

// AN ACCOUNT'S PICTURE is kept by the Profile app and shown by other apps from its address. The Profile page has
// no control for it yet, so it is set as a view sets it: through the Profile app's client plugin, on its own page.
const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
const pictureLoads = (scope, src) =>
    scope.evaluate(
        (src) =>
            new Promise((resolve) => {
                const img = new Image();
                img.onload = () => resolve(img.naturalWidth);
                img.onerror = () => resolve(0);
                img.src = src;
            }),
        src,
    );
await step(
    p,
    `${A} sets a picture; it is shown on the Profile app's own page, and to ANOTHER account on another app's page, by both addresses pages use`,
    async () => {
        const since = violations.length;
        await page.goto(`${originOf("profiles")}/`);
        await carryOn(p, A, async () => hostIs("profiles") && (await page.evaluate(READY.profiles)), 90000);
        check((await pictureLoads(page, `/avatar/${A}?before`)) === 0, "the account has a picture before it set one");
        const sent = await page.evaluate(async (image) => {
            const lib = await import("/common/common-lib.js");
            const plugin = lib.clientPlugin();
            const id = await plugin.call("set_picture", { image, content_type: "image/png" });
            const mine = await plugin.call("my_profile", {});
            return { id, avatar: mine.avatar };
        }, PNG);
        await until("the picture at the Profile app's address", async () => (await pictureLoads(page, `/avatar/${A}?after=${Date.now()}`)) === 1);
        const mine = await page.evaluate(async () => (await (await import("/common/common-lib.js")).clientPlugin().call("my_profile", {})).avatar);
        check(mine === `/avatar/${A}`, `the Profile app says the picture is at "${mine}"`);
        // Another account, in a browser profile of its own, on the Files app's page.
        const b = await person({ width: 1000, height: 700 });
        const B = `ob${rand()}`;
        await signUpAtWww(b, B);
        await b.page.goto(`${originOf("ipfs")}/`);
        await carryOn(b, B, async () => new URL(b.page.url()).host === `ipfs.${root}` && (await b.page.evaluate(READY.ipfs)), 90000);
        const direct = await pictureLoads(b.page, `${originOf("profiles")}/avatar/${A}`);
        const proxied = await pictureLoads(b.page, `/proxy/profiles/avatar/${A}`);
        const nobody = await pictureLoads(b.page, `/proxy/profiles/avatar/${B}`);
        await b.context.close();
        check(direct === 1 || proxied === 1, `${B} sees no picture of ${A}: profiles.${root}/avatar/ gave ${direct}, /proxy/profiles/avatar/ gave ${proxied}`);
        check(nobody === 0, `${B}, who set no picture, has one`);
        noViolations(since);
        return `the Profile app says its picture is at ${sent.avatar}; to ${B} on Files' page: by the Profile app's address ${direct ? "shown" : "NOT shown"}, by /proxy/profiles ${proxied ? "shown" : "NOT shown"}`;
    },
    false,
);

await step(
    p,
    "the dock (home): entered as the same account",
    async () => {
        await page.goto(`${HOME}/`);
        const entered = async () => hostIs("home") && (await page.evaluate(() => window.__home?.account)) === A;
        const quiet = await carryOn(p, A, entered, 20000).then(() => true, () => false);
        if (!quiet) {
            await page.click('#welcome:not([hidden]) [data-do="sign-in"]');
            await carryOn(p, A, entered, 90000);
        }
        await page.waitForSelector("#desktop:not([hidden]) #tiles [data-open]", { timeout: T });
        const apps = await page.locator("#tiles [data-open]").evaluateAll((list) => [...new Set(list.map((el) => el.dataset.open))]);
        for (const [app, title] of OWN) check(apps.includes(app), `${title} is not among this account's apps in the dock (${apps.join(", ")})`);
        return `this account's apps: ${apps.join(", ")}`;
    },
    false,
);

for (const [app, title] of OWN) {
    await step(
        p,
        `${title} inside the dock (home.${root}/@${app}/): its page is framed, works, and no content policy stops anything`,
        async () => {
            const since = violations.length;
            await page.goto(`${HOME}/@${app}/`);
            const end = Date.now() + 90000;
            let asked = "nothing was asked";
            for (;;) {
                const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
                if (hostIs("home") && (await connect.isVisible().catch(() => false))) {
                    asked = `the dock asked once ("${(await page.locator("#note").innerText()).replace(/\s+/g, " ").slice(0, 60)}")`;
                    await connect.click();
                    await carryOn(p, A, async () => hostIs("home"), 60000);
                } else {
                    const f = frameOf(page, app);
                    if (f && hostIs("home") && (await f.evaluate(READY[app]).catch(() => false)) && !(await page.locator("#note:not([hidden])").isVisible().catch(() => false))) break;
                }
                if (Date.now() > end) throw new Error(`${title} did not come up in its frame`);
                await page.waitForTimeout(150);
            }
            const f = frameOf(page, app);
            check(f.parentFrame() === page.mainFrame() && hostIs("home"), "the page is not a frame of the dock's page");
            const did = await WORKS[app](f, false);
            await shot(`3-${app}-in-dock`);
            noViolations(since);
            return `${asked}; ${did}`;
        },
        false,
    );
}

// What was answered, for whoever compares the two stores: one line per host and kind of file.
fs.writeFileSync(`${shots}/headers.json`, JSON.stringify({ root, loads, answers }, null, 1));
console.log("\npage loads (ms; bytes over the wire):");
for (const [app, title] of OWN) console.log(`  ${title.padEnd(9)} ${loads[app] ? `cold ${loads[app].cold} ms (${loads[app].coldBytes} B)   warm ${loads[app].warm} ms (${loads[app].warmBytes} B)` : "not measured"}`);
console.log("\nwhat each host answered its own page with:");
for (const [app] of OWN) {
    const doc = answers.find((a) => a.app === app && a.path === "/" && a.status === 200) ?? answers.find((a) => a.app === app && a.status === 200 && /text\/html/.test(a["content-type"] ?? ""));
    if (!doc) continue;
    console.log(`  ${app} ${doc.path}: served from ${doc["psibase-site-version"] ? "Files (Psibase-Site-Version " + doc["psibase-site-version"].slice(0, 16) + "…)" : "sites"}`);
    console.log(`    Content-Security-Policy: ${doc["content-security-policy"]}`);
    console.log(`    Cache-Control: ${doc["cache-control"]}   Content-Encoding: ${doc["content-encoding"] ?? "(none)"}`);
    for (const kind of [/\/assets\/.*\.js$/, /\.wasm$/]) {
        const asset = answers.find((a) => a.app === app && a.status === 200 && kind.test(a.path));
        if (asset) console.log(`    ${asset.path}: Cache-Control: ${asset["cache-control"]}   Content-Encoding: ${asset["content-encoding"] ?? "(none)"}   ${asset["content-length"] ?? "?"} bytes`);
    }
}
if (violations.length) console.log(`\ncontent-policy violations seen in the whole run:\n  ${violations.join("\n  ")}`);
await done();
