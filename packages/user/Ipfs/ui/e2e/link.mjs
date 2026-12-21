// A file's own address, typed into the address bar
// (ipfs.<network>/@<account>/<folder>/<file>), in Chromium with a virtual
// passkey against a running node whose identity gate is on
// (../../live/demo-chain.sh). gofractally/psibase#2442.
//
// What a visit must be, and never a mix of them:
//   - a file the visitor may read is SHOWN in the tab (text and source as
//     text), with no sign-in on the way;
//   - a file that needs an account: sign-in FIRST, with nothing downloaded
//     before it, and after it the same address, where the file is shown;
//   - a file of a type no browser shows is a download, and the tab is not
//     left on a sign-in page that waits for ever;
//   - a path that names nothing says so.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   BUILD=<build dir> CHAIN_DIR=<the node's directory> \
//   node link.mjs <port>
//
// BUILD and CHAIN_DIR are for the one thing no page does: the Files app is
// made public (`setPublic` on the http service, by the account `ipfs`, over
// the node's socket) for the steps where a visitor may read, and made
// private again after them. Without them those steps are skipped, and the
// run fails for it.
//
// Every step prints "ok" or "FAIL" and the run goes on: a step stands on
// its own as far as it can. Exit status 1 if any failed. SHOTS=<dir> is
// where a failed step's picture goes (default /tmp/files-link/shots).
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { addFromLink } from "../../../AppStore/ui/e2e/add-from-link.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";

const { chromium } = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "package.json"))("playwright-core");
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const host = process.env.PSIBASE_HOST;
const root = `${host}:${port}`;
const FILES = `https://ipfs.${root}`;
const SIGN_IN = `supervisor.${root}`;
const shots = process.env.SHOTS ?? "/tmp/files-link/shots";
fs.mkdirSync(shots, { recursive: true });
const T = 60000;
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = `la${rand()}`; // whose files they are
const B = `lb${rand()}`; // a visitor who makes an account on the way to a file
// The folder is `sites`, as in the report: no folder's name is special here.
const FOLDER = "sites";
const SOURCE = Buffer.from('#include <iostream>\n\nint main() {\n    std::cout << "<b>hello</b> & goodbye\\n";\n    return 0;\n}\n');
const PAGE = Buffer.from("<!doctype html><title>a page</title><h1 id=\"ran\">markup</h1><script>document.title = 'script ran'</script>\n");
const BLOB = crypto.randomBytes(2048);
// A picture of one red dot.
const DOT = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64");
// A tenth of a second of silence, and a page of nothing.
const TONE = (() => {
    const samples = Buffer.alloc(1600);
    const head = Buffer.alloc(44);
    head.write("RIFF", 0);
    head.writeUInt32LE(36 + samples.length, 4);
    head.write("WAVEfmt ", 8);
    head.writeUInt32LE(16, 16);
    head.writeUInt16LE(1, 20);
    head.writeUInt16LE(1, 22);
    head.writeUInt32LE(8000, 24);
    head.writeUInt32LE(16000, 28);
    head.writeUInt16LE(2, 32);
    head.writeUInt16LE(16, 34);
    head.write("data", 36);
    head.writeUInt32LE(samples.length, 40);
    return Buffer.concat([head, samples]);
})();
const PAPER = Buffer.from(
    "%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n",
);
const at = (name) => `${FILES}/@${A}/${FOLDER}/${name}`;

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });

/**
 * THE FILES APP'S PAGE IS USED IN HOME (gofractally/psibase#2892): the address of a FOLDER, or of a path that names
 * nothing, is the app's page, and typed into a tab it ends at home.<network>/@ipfs/<path> with the page in Home's
 * frame. A FILE's own address is the host's answer (the file's bytes), not the app's page: it stays at the top of the
 * tab, and those steps are as they were. `filesOf(tab)`: the app's page of a tab, wherever it is
 * (../../../Home/ui/e2e/in-home.mjs).
 */
const filesOf = (tab) => appIn(tab.page, "ipfs", root);
/** Answers the one thing the network may ask on the way to an app at its own address: "Continue as <account>", once. */
const continueAs = (name) => {
    let pressed = false;
    return async (tab) => {
        const go = tab.locator(`text=Continue as ${name}`);
        if (!pressed && new URL(tab.url()).host.startsWith("supervisor.") && (await go.first().isVisible().catch(() => false))) {
            pressed = true;
            await go.first().click().catch(() => {});
        }
    };
};
/** What a tab keeps of a page of its own (the one it starts with, and the vault's window a sign-up goes on in). */
const listen = (tab, page) => {
    page.on("framenavigated", (frame) => {
        if (frame === page.mainFrame()) tab.been.push(frame.url());
    });
    page.on("download", (d) => tab.downloads.push({ name: d.suggestedFilename(), after: tab.been.length }));
};
/** A browser of its own: nothing kept from another. With a passkey device unless `bare`. */
const enter = async ({ bare = false } = {}) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, acceptDownloads: true });
    const page = await context.newPage();
    // Every address the tab was at, in order, and every download it started.
    const tab = { context, page, been: [], downloads: [] };
    listen(tab, page);
    if (!bare) {
        const cdp = await context.newCDPSession(page);
        await cdp.send("WebAuthn.enable");
        const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
            options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
        });
        // (The device: its passkeys are this page's. A sign-up ends in the vault's window, which is given its own.)
        tab.device = { cdp, authenticatorId };
    }
    return tab;

};

let passed = 0;
let failed = 0;
const step = async (label, tab, fn) => {
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        failed++;
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        if (tab) {
            const shot = `${shots}/fail-${failed}.png`;
            await tab.page.screenshot({ path: shot }).catch(() => {});
            console.log(`     at ${tab.page.url()}  (${shot})`);
            console.log("     shown: " + (await shown(tab.page)).slice(0, 300));
            console.log(`     downloads: ${JSON.stringify(tab.downloads.map((d) => d.name))}`);
        }
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const shown = async (page) => ((await page.locator("body").innerText({ timeout: 5000 }).catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
const onSignIn = (url) => new URL(url).host === SIGN_IN || new URL(url).pathname.startsWith("/common/enter");
const visible = (page, sel) => page.locator(sel).isVisible().catch(() => false);

/** The tab has come to rest: the same address for 2 s, and its document loaded. */
const rest = async (page) => {
    for (let quiet = 0, last = ""; quiet < 8; ) {
        const now = page.url();
        quiet = now === last ? quiet + 1 : 0;
        last = now;
        await page.waitForTimeout(250);
    }
    await page.waitForLoadState("load").catch(() => {});
};

/**
 * An address typed into the address bar. A navigation that becomes a
 * download leaves the tab where it was, and `goto` says so by failing:
 * that is an answer here, not an error.
 */
const type = async (tab, url) => {
    tab.been.length = 0;
    tab.downloads.length = 0;
    let reply = null;
    await tab.page.goto(url, { waitUntil: "commit", timeout: T }).then(
        (r) => (reply = r),
        () => {},
    );
    return reply;
};

/** What the tab shows once it rests. */
const look = async (tab) => {
    await rest(tab.page);
    const page = tab.page;
    return {
        url: page.url(),
        text: await page.evaluate(() => document.body?.innerText ?? "").catch(() => ""),
        type: await page.evaluate(() => document.contentType).catch(() => ""),
        title: await page.title().catch(() => ""),
        markup: await page.locator("#ran").count().catch(() => 0),
    };
};

/** The file is shown as its text, at its own address, and nothing was downloaded. */
const showsSource = (tab, seen, name, bytes) => {
    check(tab.downloads.length === 0, `the file was downloaded (${tab.downloads.map((d) => d.name)}) and the tab is at ${seen.url}`);
    check(seen.url === at(name), `the tab is at ${seen.url}, not at the file's address`);
    check(seen.type === "text/plain", `the tab shows a document of type ${seen.type}`);
    check(seen.text.trim() === bytes.toString().trim(), `the tab shows: ${seen.text.replace(/\s+/g, " ").slice(0, 160)}`);
};

/**
 * Whatever the sign-in pages and the provider show is answered, for a NEW account. A sign-up lands in Home. With
 * `onward` the helper then goes on from there to the Files app's first page, at its own host (the owner's way in,
 * who was going nowhere in particular). WITHOUT IT NOTHING IS DONE AFTER HOME IS REACHED: where the new person ends
 * is then the product's own doing, for the step that says where a link's visitor ends.
 */
const signUp = async (tab, name, { onward = true } = {}) => {
    const { page } = tab;
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: T });
    await page.click("#start-providers button >> nth=0");
    // The sign-up service's first page, its provider, the invite's own page, where the name is chosen, the vault's
    // window, where the passkey is made, Home, and on to the Files app (signup-steps.mjs; gofractally/psibase#2532).
    const visitor = { context: tab.context, page, ...tab.device, log: [], visited: [], hasPrf: true, handle: name };
    await carryOn(visitor, name, { host: `home.${root}` });
    // THE TAB IS THE VAULT'S WINDOW FROM HERE, and the passkey is on that window's device.
    tab.page = visitor.page;
    tab.device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
    listen(tab, tab.page);
    // (The invite's page, which says the account is made.)
    await visitor.invitePage?.close().catch(() => {});
    // (Onward: the account types the Files app's own address, and the tab ends at Home with the app open; where the
    // app still draws at its own address the network asks "Continue as <account>" on the way.)
    // (The app's first page goes on to the account's own files, /@<account>/: the page is waited for, not the path.)
    if (onward) {
        await filesOf(tab).asPage().goto(`${FILES}/`);
        await filesOf(tab).shown({ between: addFromLink("ipfs", root, { also: continueAs(name) }) });
    }
};

/**
 * Someone who HAS an account in this browser and is not entered on the
 * Files host (the report's case): the sign-in page is passed, pressing the
 * account where it asks which. True: a sign-in page was passed.
 */
const signInAgain = async (tab, name) => {
    const { page } = tab;
    const end = Date.now() + 60000;
    let through = false;
    for (let quiet = 0; quiet < 12; ) {
        if (Date.now() > end) throw new Error(`sign-in did not end: at ${page.url()}`);
        const url = page.url();
        if (onSignIn(url)) through = true;
        if (new URL(url).host === SIGN_IN) {
            quiet = 0;
            const mine = page.locator(`#acct-list button, #view-welcome button, #mg-body button`, { hasText: name }).first();
            if (await mine.isVisible().catch(() => false)) await mine.click().catch(() => {});
        } else quiet++;
        await page.waitForTimeout(250);
    }
    return through;
};

const psibase = (body) => {
    const { BUILD, CHAIN_DIR } = process.env;
    if (!BUILD || !CHAIN_DIR) throw new Error("BUILD and CHAIN_DIR are not set: the Files app cannot be made public from here");
    return execFileSync(`${BUILD}/rust/release/psibase`, ["push", "-a", `http://${host}/`, "--proxy", `unix:${CHAIN_DIR}/socket`, "-"], { input: JSON.stringify(body), encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
};
/** The Files app answers someone with no session, or does not (`setPublic`, by the app's own account). */
const filesArePublic = (isPublic) => {
    const { BUILD, CHAIN_DIR } = process.env;
    // (The app's account pays for its own transaction: fuel from the treasury, as ../../live/fuel.sh.)
    execFileSync("bash", [path.join(import.meta.dirname, "../../live/fuel.sh"), BUILD, CHAIN_DIR, "ipfs", "10000000"], { env: process.env, stdio: "ignore" });
    psibase([{ sender: "ipfs", service: "http", method: "setPublic", data: { isPublic } }]);
};

// ---- the owner, signed in ----
const owner = await enter();
await step("an account signs up and puts a source file, a page, a picture and a file of no known type in its folder `sites`", owner, async () => {
    await filesOf(owner).asPage().goto(`${FILES}/`);
    await signUp(owner, A);
    // (The owner's tab is the vault's window from here; `page` answers as the Files app's document in it.)
    const page = filesOf(owner).asPage();
    await page.waitForFunction((who) => document.querySelector('[data-testid="whoami"]')?.textContent === who, A, { timeout: T });
    await page.waitForSelector('[data-testid="empty"]', { timeout: T });
    await page.click('[data-testid="new-folder"]');
    await page.fill('[data-testid="name-field"]', FOLDER);
    await page.press('[data-testid="name-field"]', "Enter");
    await page.locator(`[data-testid="file-row"][data-name="${FOLDER}"]`).waitFor({ state: "visible", timeout: T });
    await page.goto(`${FILES}/@${A}/${FOLDER}/`);
    await page.waitForSelector('[data-testid="empty"]', { timeout: T });
    await page.setInputFiles('[data-testid="files-input"]', [
        { name: "hello.cpp", mimeType: "text/x-c", buffer: SOURCE },
        { name: "page.html", mimeType: "text/html", buffer: PAGE },
        { name: "dot.png", mimeType: "image/png", buffer: DOT },
        { name: "blob.xyz", mimeType: "application/octet-stream", buffer: BLOB },
        { name: "tone.wav", mimeType: "audio/wav", buffer: TONE },
        { name: "paper.pdf", mimeType: "application/pdf", buffer: PAPER },
    ]);
    await page.waitForSelector('[data-testid="upload-dialog"]', { timeout: T });
    await page.waitForFunction(() => !document.querySelector('[data-testid="confirm-upload"]')?.disabled, null, { timeout: T });
    await page.click('[data-testid="confirm-upload"]');
    for (const name of ["hello.cpp", "page.html", "dot.png", "blob.xyz", "tone.wav", "paper.pdf"]) await page.locator(`[data-testid="file-row"][data-name="${name}"]`).waitFor({ state: "visible", timeout: T });
    await page.waitForFunction(() => /Uploaded 6 files/.test(document.querySelector('[data-testid="uploads-strip"]')?.textContent ?? ""), null, { timeout: T });
    return `${A}: /@${A}/${FOLDER}/`;
});

await step("(a) the owner, signed in, types a source file's address: its text is shown in the tab, nothing is downloaded, the tab stays at that address", owner, async () => {
    const reply = await type(owner, at("hello.cpp"));
    const seen = await look(owner);
    showsSource(owner, seen, "hello.cpp", SOURCE);
    check(!owner.been.some(onSignIn), `the tab went by sign-in: ${owner.been.join(" > ")}`);
    const headers = reply.headers();
    check(headers["content-type"] === "text/plain; charset=utf-8", `Content-Type: ${headers["content-type"]}`);
    check(headers["content-security-policy"] === "sandbox; default-src 'none'" && headers["x-content-type-options"] === "nosniff", `the reply's protection: ${headers["content-security-policy"]} / ${headers["x-content-type-options"]}`);
    return `${headers["content-type"]}; ${headers["content-security-policy"]}`;
});

await step("a stored page is shown as its text on the Files app's origin: its markup and its script are not run", owner, async () => {
    const reply = await type(owner, at("page.html"));
    const seen = await look(owner);
    showsSource(owner, seen, "page.html", PAGE);
    check(seen.markup === 0 && seen.title !== "script ran", `the page was taken as a page: title "${seen.title}"`);
    return reply.headers()["content-type"];
});

await step("a picture is shown in the tab, with its own type", owner, async () => {
    const reply = await type(owner, at("dot.png"));
    const seen = await look(owner);
    check(owner.downloads.length === 0 && seen.url === at("dot.png"), `downloads: ${owner.downloads.map((d) => d.name)}; at ${seen.url}`);
    const picture = await owner.page.evaluate(() => Array.from(document.images, (img) => `${img.naturalWidth}x${img.naturalHeight}`).join(","));
    check(seen.type === "image/png" && picture === "1x1", `a document of type ${seen.type} with pictures [${picture}]`);
    return `${reply.headers()["content-type"]}; ${reply.headers()["content-security-policy"]}`;
});

await step("a sound and a PDF are sent with their own type and are not downloads: the tab is at the file's address", owner, async () => {
    const said = [];
    for (const [name, kind] of [["tone.wav", "audio/wav"], ["paper.pdf", "application/pdf"]]) {
        await type(owner, at(name));
        const seen = await look(owner);
        check(owner.downloads.length === 0 && seen.url === at(name), `${name}: downloads [${owner.downloads.map((d) => d.name)}]; at ${seen.url}`);
        // (The node's reply, asked outside the tab: for a PDF the tab's own reply is the browser's viewer's.)
        const headers = (await owner.context.request.get(at(name))).headers();
        check(headers["content-type"] === kind && headers["content-security-policy"] === "sandbox; default-src 'none'", `${name}: ${headers["content-type"]}; ${headers["content-security-policy"]}`);
        // (What the browser makes of it under the sandbox is said, not judged.)
        const made = await owner.page.evaluate(() => `${document.contentType}: ${Array.from(document.body?.children ?? [], (el) => el.tagName.toLowerCase()).join(",")}${document.querySelector("video,audio")?.error ? " (the player refused it)" : ""}`).catch(() => "?");
        said.push(`${name} -> ${made}`);
    }
    return said.join(" | ");
});

await step("(e) the owner types the address of a file of no known type: it is a download, and the tab stays where it was", owner, async () => {
    const before = owner.page.url();
    await type(owner, at("blob.xyz"));
    await owner.page.waitForEvent("download", { timeout: 5000 }).catch(() => {});
    await rest(owner.page);
    check(owner.downloads.length === 1 && owner.downloads[0].name === "blob.xyz", `downloads: ${JSON.stringify(owner.downloads.map((d) => d.name))}`);
    check(owner.page.url() === before && !owner.been.some(onSignIn), `the tab went to ${owner.page.url()} by ${owner.been.join(" > ")}`);
    // (Asked with this browser's session, outside any page: a file's own document is sandboxed and asks for nothing.)
    const again = (await owner.context.request.get(at("blob.xyz"))).headers();
    const said = `${again["content-type"]}; ${again["content-security-policy"]}; ${again["x-content-type-options"]}`;
    check(said === "application/octet-stream; sandbox; default-src 'none'; nosniff", `the reply says: ${said}`);
    return said;
});

await step("(d) the owner types a path that names nothing (in the folder, and in a folder that is not there): the page says so; no download, no sign-in", owner, async () => {
    const said = [];
    for (const missing of [`${FOLDER}/nope.cpp`, "nofolder/deeper/file.txt"]) {
        await type(owner, `${FILES}/@${A}/${missing}`);
        // (The app's page says it: in Home's frame, the tab at Home's address of the same place.)
        const files = filesOf(owner);
        await files.shown();
        await files.locator('[data-testid="nothing-there"]').waitFor({ timeout: T });
        const seen = await look(owner);
        check(owner.downloads.length === 0 && !owner.been.some(onSignIn), `downloads ${owner.downloads.map((d) => d.name)}; by ${owner.been.join(" > ")}`);
        const place = files.at()?.href;
        check(place === `${FILES}/@${A}/${missing}` || place === `${FILES}/@${A}/${missing}/`, `the Files app is at ${place}`);
        if (files.where() === "home") check(seen.url === `https://home.${root}/@ipfs/@${A}/${missing}` || seen.url === `https://home.${root}/@ipfs/@${A}/${missing}/`, `the tab is at ${seen.url}`);
        const words = (await files.locator('[data-testid="nothing-there"]').innerText()).replace(/\s+/g, " ").trim();
        check(/You have nothing named /.test(words), `the page says: ${words}`);
        said.push(words.replace(/ Go to.*$/, ""));
    }
    return said.join(" | ");
});

await step("THE REPORT: someone with an account in this browser, not entered on the Files host, types a source file's address: sign-in first, nothing downloaded, then the file's text at its address", owner, async () => {
    // The Files host forgets this browser; the network's sign-in does not.
    await owner.context.clearCookies({ domain: `ipfs.${host}` });
    await type(owner, at("hello.cpp"));
    const through = await signInAgain(owner, A);
    const seen = await look(owner);
    check(through, `no sign-in was asked for: ${owner.been.join(" > ")}`);
    showsSource(owner, seen, "hello.cpp", SOURCE);
    return `by ${owner.been.map((u) => new URL(u).host.split(".")[0] + new URL(u).pathname).join(" > ")}`;
});

await step("... and the address of a file of no known type: sign-in first, then the download, and the page left behind says so with a way onward (no spinner for ever)", owner, async () => {
    await owner.context.clearCookies({ domain: `ipfs.${host}` });
    await type(owner, at("blob.xyz"));
    // Nothing is downloaded before the sign-in page has been passed.
    const through = await signInAgain(owner, A);
    await owner.page.waitForEvent("download", { timeout: 5000 }).catch(() => {});
    check(through, `no sign-in was asked for: ${owner.been.join(" > ")}`);
    check(owner.downloads.length === 1 && owner.downloads[0].name === "blob.xyz", `downloads: ${JSON.stringify(owner.downloads.map((d) => d.name))}`);
    const first = owner.been.findIndex(onSignIn);
    check(first >= 0 && owner.downloads[0].after > first, "the download came before sign-in");
    // The page the download left the tab on: within 10 s it says what happened and offers a way on.
    const end = Date.now() + 10000;
    let words = "";
    let ways = [];
    while (Date.now() < end) {
        words = await shown(owner.page);
        ways = await owner.page.locator("a[href]:visible").evaluateAll((list) => list.map((a) => a.getAttribute("href")));
        if (/download/i.test(words) && ways.length > 0) break;
        await owner.page.waitForTimeout(500);
    }
    check(/download/i.test(words) && ways.length > 0, `the tab is left at ${owner.page.url()} showing "${words}" with ways on: [${ways}]`);
    check(!(await visible(owner.page, ".mark")), "the spinner still turns");
    // The way onward leads into the app, signed in.
    await owner.page.locator("a[href]:visible").last().click();
    await filesOf(owner).shown();
    await filesOf(owner).asPage().waitForFunction((who) => document.querySelector('[data-testid="whoami"]')?.textContent === who, A, { timeout: T });
    return `"${words}"; then ${filesOf(owner).at()?.pathname} (${filesOf(owner).where() === "home" ? "in Home" : "at its own address"})`;
});

// ---- a visitor with no account, where a file needs one ----
const visitor = await enter();
await step("(c) a visitor with no session types the address of a file that needs an account: the sign-in page, and nothing downloaded", visitor, async () => {
    await type(visitor, at("hello.cpp"));
    await visitor.page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    check(new URL(visitor.page.url()).host === SIGN_IN, `the tab is at ${visitor.page.url()}`);
    check(visitor.downloads.length === 0, `downloaded before sign-in: ${visitor.downloads.map((d) => d.name)}`);
    return `by ${visitor.been.map((u) => new URL(u).host.split(".")[0] + new URL(u).pathname).join(" > ")}`;
});
// A NEW PERSON ARRIVING WITH A LINK ENDS WHERE THE LINK LED (0fc035a0ef): the sign-up service keeps the place with
// the sign-up, Home is told it on arrival (`next=ipfs/<the file's path>`) and opens it IN THE DOCK: the tab is at
// Home's address of the place, `home.<network>/@ipfs/<the file's path>`, and the Files host's document at the file's
// own address is in a frame of that page. NOTHING HERE GOES ANYWHERE after the sign-up: where the tab ends is the
// product's doing. (Before the dock, the tab itself ended at the file's address on the Files host; for a week a
// sign-up ended in Home's welcome and this step typed the address again.)
await step("(c) ... makes an account there, and ends where the link led with nothing more done: Home's dock at the file's place, the file's text in its frame, nothing downloaded", visitor, async () => {
    await signUp(visitor, B, { onward: false });
    const { page } = visitor;
    const place = `https://home.${root}/@ipfs/@${A}/${FOLDER}/hello.cpp`;
    await page.waitForURL(place, { timeout: T }).catch(() => {});
    await rest(page);
    check(page.url() === place, `the tab is at ${page.url()}, not at ${place}`);
    // The file itself: the one frame of the dock's page that is on the Files host, at the file's own address.
    const end = Date.now() + T;
    let frames = [];
    for (;;) {
        frames = page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith(`${FILES}/`));
        if (frames.length === 1 && frames[0].url() === at("hello.cpp") && (await frames[0].evaluate(() => document.readyState).catch(() => "")) === "complete") break;
        check(Date.now() < end, `the frames on the Files host are [${frames.map((f) => f.url())}], not the one at ${at("hello.cpp")}; the page shows: ${(await shown(page)).slice(0, 200)}`);
        await page.waitForTimeout(250);
    }
    const [file] = frames;
    const seen = { type: await file.evaluate(() => document.contentType), text: await file.evaluate(() => document.body?.innerText ?? "") };
    check(seen.type === "text/plain", `the frame shows a document of type ${seen.type}`);
    check(seen.text.trim() === SOURCE.toString().trim(), `the frame shows: ${seen.text.replace(/\s+/g, " ").slice(0, 160)}`);
    check(visitor.downloads.length === 0, `the file was downloaded (${visitor.downloads.map((d) => d.name)})`);
    // The dock says who it is, and no line of a link that could not be opened.
    check((await shown(page)).includes(`@${B}`), `the dock does not name ${B}: ${(await shown(page)).slice(0, 200)}`);
    check(!(await visible(page, "#carried")) && !(await visible(page, "#stray-open")), `the dock says the link was not opened: ${(await shown(page)).slice(0, 300)}`);
    return `${B} at ${new URL(page.url()).host.split(".")[0]}${new URL(page.url()).pathname}, the frame at ${new URL(file.url()).pathname}`;
});
await step("(d) a visitor with no session and a path that names nothing: sign-in, as for any path (what an account has is not said to nobody); no download", null, async () => {
    const nobody = await enter({ bare: true });
    await type(nobody, `${FILES}/@${A}/${FOLDER}/nope.cpp`);
    await nobody.page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    check(nobody.downloads.length === 0, `downloads: ${nobody.downloads.map((d) => d.name)}`);
    await nobody.context.close();
});

// ---- a visitor with no account, where visitors may read ----
let isPublic = false;
await step("the Files app is made public: it answers someone with no session", null, async () => {
    filesArePublic(true);
    isPublic = true;
});
const guest = await enter({ bare: true });
await step("(b) a visitor with no session types the address of a file visitors may read: its text is shown, no sign-in page, nothing downloaded", guest, async () => {
    check(isPublic, "the Files app was not made public");
    await type(guest, at("hello.cpp"));
    const seen = await look(guest);
    showsSource(guest, seen, "hello.cpp", SOURCE);
    check(!guest.been.some(onSignIn), `the tab went by sign-in: ${guest.been.join(" > ")}`);
});
await step("(e) ... and of a file of no known type: a download, and the tab is not sent to sign in", guest, async () => {
    check(isPublic, "the Files app was not made public");
    const before = guest.page.url();
    await type(guest, at("blob.xyz"));
    await guest.page.waitForEvent("download", { timeout: 5000 }).catch(() => {});
    await rest(guest.page);
    check(guest.downloads.length === 1 && guest.downloads[0].name === "blob.xyz", `downloads: ${JSON.stringify(guest.downloads.map((d) => d.name))}`);
    check(guest.page.url() === before && !guest.been.some(onSignIn), `the tab went to ${guest.page.url()} by ${guest.been.join(" > ")}`);
});
await step("(d) ... and a path that names nothing: the page says so; no download, no sign-in", guest, async () => {
    check(isPublic, "the Files app was not made public");
    await type(guest, `${FILES}/@${A}/${FOLDER}/nope.cpp`);
    await filesOf(guest).shown();
    await filesOf(guest).locator('[data-testid="nothing-there"]').waitFor({ timeout: T });
    const words = (await filesOf(guest).locator('[data-testid="nothing-there"]').innerText()).replace(/\s+/g, " ").trim();
    check(guest.downloads.length === 0 && !guest.been.some(onSignIn), `downloads ${guest.downloads.map((d) => d.name)}; by ${guest.been.join(" > ")}`);
    check(new RegExp(`${A} has nothing named `).test(words), `the page says: ${words}`);
    return words.replace(/ Go to.*$/, "");
});
if (isPublic)
    await step("the Files app is made private again", null, async () => {
        filesArePublic(false);
    });

console.log(`\n${passed} passed, ${failed} failed`);
await browser.close();
process.exit(failed ? 1 : 0);
