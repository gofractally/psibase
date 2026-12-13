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

// AN ACCOUNT'S PICTURE (gofractally/psibase#2524) IS A FILE OF THE PERSON'S OWN FILES, at one path
// (`apps/profiles/avatar`): the Profile page hands the chosen file to its plugin, which asks the FILES app's plugin
// to write it; Files asks the person, once, whether Profile may keep files for them. Other apps show it from the
// Profile app's address THROUGH THEIR OWN HOST (`/proxy/profiles/avatar/<account>`), which answers by reading that
// file and only where its bytes are a picture.
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
const MARK = `ran-${rand()}`;
/** What a hostile "picture" would do if anything ran it: it says so in the title and asks the host for a marked address. */
const SCRIPT = `<script>document.title="ran";new Image().src="/common/${MARK}";fetch("/common/${MARK}")</script>`;
const HOSTILE_PAGE = Buffer.from(`<!doctype html><html><head><title>before</title></head><body>${SCRIPT}</body></html>`);
const HOSTILE_SVG = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" onload="document.title='ran'">${SCRIPT}<rect width="8" height="8"/></svg>`);
/** A real picture that goes on as a page. */
const BOTH = Buffer.concat([PNG, HOSTILE_PAGE]);
const NOT_A_PICTURE = "That file is not a picture. A picture is a PNG, JPEG or WebP image.";
const ran = [];
const watch = (ctx) => ctx.on("request", (r) => r.url().includes(MARK) && ran.push(r.url()));
watch(context);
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
/** What `url` is answered with, asked with this person's cookies and by no page: the status, the headers, the bytes. */
const answer = async (person, url, headers = {}) => {
    const r = await person.context.request.get(url, { headers, maxRedirects: 0, failOnStatusCode: false });
    return { status: r.status(), headers: r.headers(), body: await r.body().catch(() => Buffer.alloc(0)) };
};
const AVATAR = `${originOf("profiles")}/avatar/${A}`;
const FOLDER = `${originOf("ipfs")}/@${A}/apps/profiles/`;
/** The Profile page, entered as this account, with what it says of the picture. */
const profilePage = async () => {
    await page.goto(`${originOf("profiles")}/`);
    await carryOn(p, A, async () => hostIs("profiles") && (await page.evaluate(READY.profiles)), 90000);
    await until("the picture control", async () => !(await page.locator("#choose-picture").isDisabled()));
};
const shownPicture = () => page.locator("#picture img").evaluate((img) => (img.complete ? img.naturalWidth : -1)).catch(() => 0);
const pictureSays = () => page.locator("#picture-status").textContent();
const choose = (name, mimeType, buffer) => page.locator("#picture-file").setInputFiles([{ name, mimeType, buffer }]);
/** Puts a file named `avatar` in the folder of the picture, in the Files page, as the account itself (no plugin of Profile's is asked). */
const putInFiles = async (buffer, expect) => {
    await page.goto(FOLDER);
    await carryOn(p, A, async () => hostIs("ipfs") && (await page.evaluate(READY.ipfs)), 90000);
    await page.locator('[data-testid="files-input"]').setInputFiles([{ name: "avatar", mimeType: "application/octet-stream", buffer }]);
    await page.locator('[data-testid="upload-dialog"]').waitFor({ timeout: T });
    await until("the upload's estimate", async () => !(await page.locator('[data-testid="confirm-upload"]').isDisabled()));
    await page.locator('[data-testid="confirm-upload"]').click();
    await until("the file of the folder to be the one put there", async () => (await answer(p, `${FOLDER}avatar`)).body.equals(buffer));
    return until(`the picture's address to answer ${expect}`, async () => {
        const got = await answer(p, AVATAR);
        return got.status === expect ? got : undefined;
    });
};
let b, B;

await step(
    p,
    `${A} chooses a picture on the Profile page: Files asks, once, whether Profile may keep files; allowed, the picture is on the page`,
    async () => {
        const since = violations.length;
        await profilePage();
        check((await answer(p, AVATAR)).status === 404, "the account has a picture before it set one");
        check((await page.locator("#picture img").count()) === 0, "the page shows a picture before one was set");
        await choose("me.png", "image/png", PNG);
        // No grant yet: the page says whose decision it is, in that app's words, beside one button.
        await until("the page to say that Files decides", async () => (await page.locator("#picture-decide").isVisible()) || /Saved/.test(await pictureSays()));
        let asked = "nothing was asked";
        if (await page.locator("#picture-decide").isVisible()) {
            asked = `the page said "${(await pictureSays()).trim()}"`;
            await page.locator("#picture-decide").click();
            await carryOn(p, A, async () => hostIs("ipfs") && new URL(page.url()).pathname === "/approve.html" && (await page.locator('[data-testid="approve-yes"]').isVisible()), 90000);
            const question = `${await page.locator('[data-testid="approve-asker"]').innerText()} ${await page.locator('[data-testid="approve-asks"]').innerText()}`.replace(/\s+/g, " ");
            check(/profiles/.test(question), `Files' question does not name the app: "${question}"`);
            asked += `; Files asked "${question}"`;
            await shot("4-files-asks-for-profile");
            await page.locator('[data-testid="approve-yes"]').click();
            await page.locator("#other-link").waitFor({ timeout: T });
            await page.locator("#other-link").click();
            await carryOn(p, A, async () => hostIs("profiles") && (await page.evaluate(READY.profiles)), 90000);
        }
        // Back on the Profile page the picture that was chosen is saved without choosing it again.
        await until("the picture to be saved", async () => /^(Saved|Not saved)/.test(await pictureSays()), 90000);
        check((await pictureSays()) === "Saved", `the page says "${await pictureSays()}"`);
        await until("the picture on the page", async () => (await shownPicture()) === 1);
        const got = await answer(p, AVATAR);
        check(got.status === 200 && got.body.equals(PNG), `the picture's address answers ${got.status} with ${got.body.length} bytes`);
        // Chosen again (another picture, as another kind would be): nothing is asked the second time.
        await choose("again.png", "image/png", PNG);
        await until("the second save", async () => /^(Saved|Not saved)/.test(await pictureSays()));
        check((await pictureSays()) === "Saved" && !(await page.locator("#picture-decide").isVisible()), `the second time the page says "${await pictureSays()}"`);
        await page.reload();
        await until("the picture after the page is loaded again", async () => (await shownPicture()) === 1);
        await shot("4-profile-with-picture");
        noViolations(since);
        return asked;
    },
    false,
);

await step(
    p,
    "what is not a picture is refused in plain words: text, an SVG and a page, each named .png; the picture stays",
    async () => {
        await profilePage();
        const said = [];
        for (const [what, buffer] of [
            ["text", Buffer.from("hello")],
            ["an SVG", HOSTILE_SVG],
            ["a page", HOSTILE_PAGE],
        ]) {
            await choose("holiday.png", "image/png", buffer);
            await until(`an answer for ${what}`, async () => /^Not saved|^Saved/.test(await pictureSays()));
            check((await pictureSays()) === `Not saved: ${NOT_A_PICTURE}`, `${what} named .png: the page says "${await pictureSays()}"`);
            said.push(await pictureSays());
        }
        const got = await answer(p, AVATAR);
        check(got.status === 200 && got.body.equals(PNG), "the picture is not the one that was set");
        check(ran.length === 0, `something ran: ${ran.join(", ")}`);
        return said[0];
    },
    false,
);

await step(
    p,
    `another account sees ${A}'s picture: on the Profile app, and on Contacts (through Contacts' own host); the Profile app's host refuses another app's page`,
    async () => {
        b = await person({ width: 1000, height: 700 });
        watch(b.context);
        B = `ob${rand()}`;
        await signUpAtWww(b, B);
        const on = async (app, ready) => {
            await b.page.goto(`${originOf(app)}/`);
            await carryOn(b, B, async () => new URL(b.page.url()).host === `${app}.${root}` && (await b.page.evaluate(ready)), 90000);
        };
        // On the Profile app, as the other account. (It lets Contacts read profiles here, as its own page's list does.)
        await on("profiles", READY.profiles);
        check((await pictureLoads(b.page, `/avatar/${A}`)) === 1, `${B} is not shown ${A}'s picture at the Profile app's address`);
        check((await pictureLoads(b.page, `/avatar/${B}`)) === 0, `${B}, who set no picture, has one`);
        await b.page.evaluate(async () => (await import("/common/common-lib.js")).clientPlugin().call("grant", { app: "contacts" }));
        // On Contacts: the person is added, and the row has their picture.
        await on("contacts", () => !!document.querySelector('[data-testid="add"]'));
        // WHY another app's page is not shown the picture from the Profile app's own host: the node refuses every
        // request one app's page makes of another app's host (HttpServer, "No requests between app subdomains"),
        // and the browser reports a refusal it may not show as a failed load (ERR_BLOCKED_BY_ORB). The node's own
        // answer, asked for as the browser asks for an image from Contacts' page:
        const refused = await answer(b, AVATAR, { Referer: `${originOf("contacts")}/`, "Sec-Fetch-Site": "same-site", "Sec-Fetch-Mode": "no-cors", "Sec-Fetch-Dest": "image" });
        const failures = [];
        b.page.on("requestfailed", (r) => r.url().startsWith(`${originOf("profiles")}/avatar/`) && failures.push(r.failure()?.errorText));
        const direct = await pictureLoads(b.page, AVATAR);
        const proxied = await pictureLoads(b.page, `/proxy/profiles/avatar/${A}`);
        check(proxied === 1, `through Contacts' own host the picture is not shown`);
        check(direct === 0 && refused.status === 403, `the Profile app's host answers another app's page: the image ${direct ? "loaded" : "did not load"}, the node answered ${refused.status}`);
        await b.page.locator('[data-testid="add"]').first().click();
        await b.page.locator('[data-testid="add-form"] #account').fill(A);
        await b.page.locator('[data-testid="add-form"] button[type="submit"]').click();
        const row = b.page.locator(`[data-testid="contact-row"]`, { hasText: A }).first();
        await row.waitFor({ timeout: T });
        const show = b.page.locator('[data-testid="profiles-line"] button', { hasText: "Show them" });
        if (await show.isVisible().catch(() => false)) await show.click();
        const face = row.locator('[data-testid="picture"]');
        const end = Date.now() + T;
        while (!(await face.evaluate((img) => img.complete && img.naturalWidth > 0).catch(() => false))) {
            if (Date.now() > end) throw new Error(`Contacts does not show ${A}'s picture: the row says "${(await row.innerText()).replace(/\s+/g, " ")}"; the line says "${(await b.page.locator('[data-testid="profiles-line"]').innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
            await b.page.waitForTimeout(200);
        }
        const src = await face.getAttribute("src");
        check(src === `/proxy/profiles/avatar/${A}`, `Contacts asks for the picture at ${src}`);
        check((await row.innerText()).includes(NAME), `the row does not say "${NAME}": ${(await row.innerText()).replace(/\s+/g, " ")}`);
        await b.page.screenshot({ path: `${shots}/5-contacts-shows-the-picture.png` }).catch(() => {});
        return `to ${B}: on the Profile app shown; on Contacts shown from ${src}; asked of profiles.${root} by Contacts' page: ${direct ? "shown" : `NOT shown (the browser: ${failures[0] ?? "no load"}; the node answers such a request ${refused.status} ${refused.body.toString().slice(0, 110)})`}`;
    },
    false,
);

await step(
    p,
    `the picture is a file of ${A}'s own files: Files lists it at apps/profiles/avatar, and the Profile app's address answers with that file`,
    async () => {
        await page.goto(FOLDER);
        await carryOn(p, A, async () => hostIs("ipfs") && (await page.evaluate(READY.ipfs)), 90000);
        await until("avatar in the list", async () => (await fileRows(page)).includes("avatar"));
        check((await page.locator('[data-testid="file-row"][data-name="avatar"]').getAttribute("data-kind")) === "file", "avatar is not listed as a file");
        await shot("6-files-lists-the-picture");
        const file = await answer(p, `${FOLDER}avatar`);
        check(file.status === 200 && file.body.equals(PNG), `the file answers ${file.status} with ${file.body.length} bytes`);
        const got = await answer(p, AVATAR);
        // The file's content id is the picture's tag: the picture is read from the file, and kept nowhere else.
        const listed = await page.evaluate(async (who) => (await (await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ resolve(account: "${who}", folder: "", path: "apps/profiles/avatar") { handle size } }` })).json()).data.resolve, A);
        check(got.headers.etag === `"${listed.handle}"`, `the picture's tag is ${got.headers.etag}; the file's id is ${listed.handle}`);
        // The package that is installed does not need `sites`.
        if (process.env.PACKAGES) {
            const { execFileSync } = await import("node:child_process");
            const meta = JSON.parse(execFileSync("unzip", ["-p", `${process.env.PACKAGES}/Profiles.psi`, "meta.json"]).toString());
            check(!meta.depends.some((d) => d.name === "Sites"), `the package Profiles depends on ${meta.depends.map((d) => d.name).join(", ")}`);
        }
        return `${(await fileRows(page)).join(", ")} in ${FOLDER}; ${listed.size} bytes, id ${listed.handle}`;
    },
    false,
);

await step(
    p,
    "the picture's address opened by itself in a tab: a picture, sandboxed, that runs nothing; a page put there by the account's own hand is not served; a picture that goes on as a page is a picture",
    async () => {
        const opened = async () => {
            const response = await page.goto(AVATAR);
            await page.waitForTimeout(700);
            const kind = await Promise.race([page.evaluate(() => document.contentType), new Promise((resolve) => setTimeout(() => resolve("(the document runs no script)"), 1500))]).catch(() => "(the document runs no script)");
            return { status: response.status(), headers: response.headers(), kind };
        };
        const safe = (got, what) => {
            check(got.headers["x-content-type-options"] === "nosniff", `${what}: X-Content-Type-Options is ${got.headers["x-content-type-options"]}`);
            check(!/html|svg|xml|javascript/.test(got.headers["content-type"] ?? ""), `${what}: Content-Type is ${got.headers["content-type"]}`);
            check(ran.length === 0, `${what}: something ran (${ran.join(", ")})`);
        };
        // The picture as it was set.
        const picture = await opened();
        check(picture.status === 200 && picture.headers["content-type"] === "image/png", `the picture is answered ${picture.status} ${picture.headers["content-type"]}`);
        check(picture.headers["content-security-policy"] === "sandbox; default-src 'none'", `Content-Security-Policy is ${picture.headers["content-security-policy"]}`);
        safe(picture, "the picture");
        await shot("7-the-picture-in-a-tab");
        fs.writeFileSync(`${shots}/picture-headers.json`, JSON.stringify(picture.headers, null, 1));
        const lines = ["content-type", "x-content-type-options", "content-security-policy", "cache-control", "etag", "cross-origin-resource-policy", "access-control-allow-origin", "content-disposition"].map((name) => `${name}: ${picture.headers[name] ?? "(not sent)"}`);
        console.log(`     the picture's response headers:\n       ${lines.join("\n       ")}`);
        // A page, and an SVG, put at the path in Files by the account itself: not a picture, so not served.
        for (const [what, buffer] of [["a page", HOSTILE_PAGE], ["an SVG", HOSTILE_SVG]]) {
            const got = await putInFiles(buffer, 404);
            safe(got, `${what} at the path (asked for)`);
            const tab = await opened();
            check(tab.status === 404, `${what} at the path is answered ${tab.status} in a tab`);
            safe(tab, `${what} at the path (in a tab)`);
            check((await page.title().catch(() => "")) !== "ran", `${what} at the path ran its script`);
        }
        // A real picture that goes on as a page, chosen on the Profile page (by its first bytes it IS a picture, so
        // the plugin takes it): served as the picture it begins as, and nothing of the rest runs. (Put in Files
        // by hand it would be stored compressed, as Files stores what compresses, and a compressed file is not
        // served as a picture at all: the service's tests put each kind there as it is.)
        await profilePage();
        await choose("both.png", "image/png", BOTH);
        await until("the save", async () => /^(Saved|Not saved)/.test(await pictureSays()));
        check((await pictureSays()) === "Saved", `the page says "${await pictureSays()}"`);
        const both = await until("the picture's address to answer with it", async () => {
            const got = await answer(p, AVATAR);
            return got.status === 200 && got.body.equals(BOTH) ? got : undefined;
        });
        check(both.headers["content-type"] === "image/png", `a picture that goes on as a page is answered as ${both.headers["content-type"]}`);
        const tab = await opened();
        check(tab.status === 200 && tab.headers["content-type"] === "image/png" && tab.headers["content-security-policy"] === "sandbox; default-src 'none'", `in a tab: ${tab.status} ${tab.headers["content-type"]}; ${tab.headers["content-security-policy"]}`);
        safe(tab, "a picture that goes on as a page");
        check((await page.title().catch(() => "")) !== "ran", "a picture that goes on as a page ran its script");
        // ... and where pages show it: as an image on the Profile page, and nothing runs there either.
        await profilePage();
        await until("the picture on the page", async () => (await shownPicture()) === 1);
        await page.waitForTimeout(500);
        check(ran.length === 0 && (await page.title()) !== "ran", `shown as a picture, something ran (${ran.join(", ")})`);
        return `in a tab the document is ${picture.kind}; a page and an SVG at the path: 404; a picture that goes on as a page: ${tab.headers["content-type"]}, nothing ran`;
    },
    false,
);

await step(
    p,
    `${A} deletes the file in Files: the picture is gone from the Profile page, from its address, and from Contacts as the other account sees it`,
    async () => {
        await page.goto(FOLDER);
        await carryOn(p, A, async () => hostIs("ipfs") && (await page.evaluate(READY.ipfs)), 90000);
        await until("avatar in the list", async () => (await fileRows(page)).includes("avatar"));
        await page.locator('[data-testid="file-row"][data-name="avatar"] [data-testid="row-menu"]').click();
        await page.locator('[role="menuitem"][data-action="unpin"]').click();
        await page.locator('[data-testid="unpin-dialog"]').waitFor({ timeout: T });
        await until("the delete's summary", async () => !(await page.locator('[data-testid="confirm-unpin"]').isDisabled()));
        await page.locator('[data-testid="confirm-unpin"]').click();
        await until("the file to be gone from the list", async () => !(await fileRows(page)).includes("avatar"));
        await until("the picture's address to say not found", async () => (await answer(p, AVATAR)).status === 404);
        await profilePage();
        await page.waitForTimeout(800);
        check((await page.locator("#picture img").count()) === 0, "the Profile page still shows a picture");
        check(await page.locator("#remove-picture").isHidden(), "the Profile page still offers to remove a picture");
        // The other account, on Contacts: the page loaded again shows the identicon, and the picture's address says not found.
        check((await answer(b, `${originOf("contacts")}/proxy/profiles/avatar/${A}`)).status === 404, "through Contacts' own host the picture is still answered");
        await b.page.reload();
        const row = b.page.locator(`[data-testid="contact-row"]`, { hasText: A }).first();
        await row.waitFor({ timeout: T });
        await until("the identicon in the row", async () => (await row.locator('[data-testid="identicon"]').count()) === 1 && (await row.locator('[data-testid="picture"]').count()) === 0);
        // Set again from the Profile page and removed THERE: the same, and nothing is asked.
        await choose("me.png", "image/png", PNG);
        await until("the picture to be saved again", async () => /^(Saved|Not saved)/.test(await pictureSays()));
        check((await pictureSays()) === "Saved", `the page says "${await pictureSays()}"`);
        await until("the picture on the page", async () => (await shownPicture()) === 1);
        await page.locator("#remove-picture").click();
        await until("the removal", async () => /^(Removed|Not removed)/.test(await pictureSays()));
        check((await pictureSays()) === "Removed", `the page says "${await pictureSays()}"`);
        await until("the picture's address to say not found", async () => (await answer(p, AVATAR)).status === 404);
        check((await page.locator("#picture img").count()) === 0, "the Profile page still shows a picture after Remove");
        await b.context.close();
        check(ran.length === 0, `something ran: ${ran.join(", ")}`);
        return "gone from the Profile page, the address (404) and Contacts; set again and removed on the Profile page";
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
