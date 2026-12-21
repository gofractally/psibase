// The Files page (ipfs.<network>/@<account>/<path>), a view of the file
// store's client plugin, end to end in Chromium with a virtual passkey
// against a running node (../../live/demo-chain.sh): sign up, make a
// folder, upload, rename, move, copy, download, a file of more than one
// part, a file that is stored compressed (more than 1 MiB of it) and
// comes back as it was, a site folder, unpin; and a second account that
// sees the first one's files and can change nothing.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   BUILD=<build dir> CHAIN_DIR=<the node's directory> \
//   node files.mjs <port>
//
// BUILD and CHAIN_DIR are for the one thing no page does: on a chain that
// bills, a new account's fuel does not pay for a transaction of 2 MiB, and
// the script gives the account fuel from the treasury (../../live/fuel.sh)
// when the page says so, then presses Continue.
//
// SHOTS=<dir> is where pictures go (default /tmp/ipfs-ui/shots). Every step
// prints "ok" or "FAIL"; the first failure ends the run.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";

import { addFromLink } from "../../../AppStore/ui/e2e/add-from-link.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = `fa${rand()}`;
const B = `fb${rand()}`;
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const FILES = `https://ipfs.${root}`;
const shots = process.env.SHOTS ?? "/tmp/ipfs-ui/shots";
const work = process.env.WORK ?? "/tmp/ipfs-ui/e2e-work";
fs.mkdirSync(shots, { recursive: true });
fs.mkdirSync(`${work}/mysite/css`, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const T = 60000;

const log = [];
/** This script's ears on a page (the one a context starts with, and the vault's window a sign-up goes on in). */
const listen = (page) => {
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
    });
};
/**
 * THE FILES APP IS USED IN HOME (gofractally/psibase#2892): its own address typed into a tab ends at
 * home.<network>/@ipfs/<path> with the page in Home's frame. `page` below is the tab answering as the Files app's
 * document while it shows it, in Home's frame or as the tab itself, and as the tab's own document otherwise (the
 * sign-in pages): ../../../Home/ui/e2e/in-home.mjs `asPage`. `page.tab` is the tab itself.
 */
const files = (tab) => appIn(tab, "ipfs", root);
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
const enter = async () => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, acceptDownloads: true });
    await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
    await context.addInitScript(() => {
        window.__refused = [];
        document.addEventListener("securitypolicyviolation", (e) => window.__refused.push(`${e.violatedDirective} ${e.blockedURI}`));
    });
    const page = await context.newPage();
    listen(page);
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    return { context, page: files(page).asPage(), device: { cdp, authenticatorId } };
};

// (`device`: the passkeys of `page`.)
let { context, page, device } = await enter();
let passed = 0;
const step = async (label, fn) => {
    log.length = 0;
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
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 600));
        for (const l of log.slice(-25)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});
const row = (name) => page.locator(`[data-testid="file-row"][data-name="${name}"]`);
const rows = () => page.locator('[data-testid="file-row"]').evaluateAll((list) => list.map((el) => el.dataset.name));
const listed = (name) => row(name).waitFor({ state: "visible", timeout: T });
const gone = (name) => row(name).waitFor({ state: "detached", timeout: T });
const menu = async (name, action) => {
    // (A menu that was just used is gone before the next one is opened.)
    await page.locator('[role="menu"]').waitFor({ state: "detached", timeout: T });
    await row(name).locator('[data-testid="row-menu"]').click();
    await page.locator(`[role="menuitem"][data-action="${action}"]`).click();
};
const words = async (sel) => ((await page.locator(sel).first().innerText()) ?? "").replace(/\s+/g, " ").trim();
// Signing up, as the wallet's suite does it (Tokens/ui/e2e/wallet.mjs):
// whatever the sign-in pages and the provider show is answered until this
// app is reached.
const signUp = async (name, to) => {
    await page.goto(to);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: T });
    await page.click("#start-providers button >> nth=0");
    // The sign-up service's first page, its provider, the invite's own page, where the name is chosen, the vault's
    // window, where the passkey is made, Home, and on to the Files app (signup-steps.mjs; gofractally/psibase#2532).
    // (A sign-up ends in Home. The account then types the Files app's own address: the tab ends at Home with the
    // app open; where the app still draws at its own address the network asks "Continue as <account>" on the way.)
    const visitor = { context, page: page.tab, ...device, log: [], visited: [], hasPrf: true, handle: name };
    await carryOn(visitor, name, { host: `home.${root}` });
    await visitor.invitePage?.close().catch(() => {});
    // THE ACCOUNT'S PAGE IS THE VAULT'S WINDOW FROM HERE, and the passkey is on that window's device.
    listen(visitor.page);
    page = files(visitor.page).asPage();
    device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
    // (The app's first page goes on to the account's own files, /@<account>/: the page is waited for, not the path.)
    await page.goto(`${FILES}/`);
    await files(visitor.page).shown({ between: addFromLink("ipfs", root, { also: continueAs(name) }) });
    if (files(visitor.page).where() === "home") check(new URL(visitor.page.url()).pathname.startsWith("/@ipfs/"), `the tab is at ${visitor.page.url()}, not at Home with the Files app open`);
    await page.waitForFunction((who) => document.querySelector('[data-testid="whoami"]')?.textContent === who, name, { timeout: T });
};
/** Dialog 2: waits for the estimate, says what it shows, presses Upload. */
const confirmUpload = async () => {
    await page.waitForSelector('[data-testid="upload-dialog"]', { timeout: T });
    await page.waitForFunction(() => !document.querySelector('[data-testid="confirm-upload"]')?.disabled, null, { timeout: T });
    const said = await words('[data-testid="upload-dialog"]');
    check(/New storage:/.test(said), `the dialog shows no new storage: ${said}`);
    check(!/ost: \d/.test(said), `the dialog shows a raw price: ${said}`);
    await page.click('[data-testid="confirm-upload"]');
    return said;
};
/** Presses Download in a row's menu; the bytes that were saved. */
const downloaded = async (name) => {
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: 120000 }), menu(name, "download")]);
    check(download.suggestedFilename() === name, `saved as ${download.suggestedFilename()}`);
    const to = `${work}/down-${Date.now()}`;
    await download.saveAs(to);
    return fs.readFileSync(to);
};
const sha = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex").slice(0, 16);
const refused = () => page.evaluate(() => window.__refused ?? []);
/**
 * What was copied. Read by the tab's own document: in Home the app's page is in a frame, which may write to the
 * clipboard on a press and is not let read it (the frame is given no `clipboard-read`); the tab's document is.
 */
const copied = () => page.tab.evaluate(() => navigator.clipboard.readText());

const NOTES = Buffer.from("notes of the first file\n".repeat(40));
const SECOND = Buffer.from("the second file\n".repeat(25));
const BIG = crypto.randomBytes((3 << 20) + 123);
const INDEX = Buffer.from('<!doctype html><title>my site</title><link rel="stylesheet" href="css/main.css"><h1>My site</h1>\n');
const CSS = Buffer.from("h1 { color: rebeccapurple; }\n");
fs.writeFileSync(`${work}/mysite/index.html`, INDEX);
fs.writeFileSync(`${work}/mysite/css/main.css`, CSS);

await step("signing up brings a new account to its own files, which are empty", async () => {
    await signUp(A, `${FILES}/`);
    await page.waitForURL((u) => u.pathname === `/@${A}/`, { timeout: T });
    await page.waitForSelector('[data-testid="empty"]', { timeout: T });
    check((await rows()).length === 0, `rows: ${await rows()}`);
    check(/Your files/.test(await words('[data-testid="path"]')), "the path line does not say Your files");
    await shot("1-empty");
    return `${A} at ${new URL(page.url()).pathname}`;
});

await step("New folder: a name typed in place makes it", async () => {
    await page.click('[data-testid="new-folder"]');
    await page.fill('[data-testid="name-field"]', "docs");
    await page.press('[data-testid="name-field"]', "Enter");
    await listed("docs");
    check((await row("docs").getAttribute("data-kind")) === "folder", "docs is not listed as a folder");
});

await step("Upload files: two small files, asked about first, then listed with size and type", async () => {
    await page.setInputFiles('[data-testid="files-input"]', [
        { name: "a.txt", mimeType: "text/plain", buffer: NOTES },
        { name: "b.txt", mimeType: "text/plain", buffer: SECOND },
    ]);
    const said = await confirmUpload();
    await listed("a.txt");
    await listed("b.txt");
    const line = (await row("a.txt").innerText()).replace(/\s+/g, " ");
    // (960 bytes of text, kept for pages and apps: stored compressed, and the row says which size it shows.)
    check(/a\.txt \d+ bytes stored text/.test(line), `the row reads: ${line}`);
    check(Number(line.match(/a\.txt (\d+) bytes/)[1]) < NOTES.length, `the stored size is not smaller than the file: ${line}`);
    await page.waitForFunction(() => /Uploaded 2 files/.test(document.querySelector('[data-testid="uploads-strip"]')?.textContent ?? ""), null, { timeout: T });
    await shot("2-uploaded");
    return said.replace(/^.*?(Already stored)/, "$1").slice(0, 200);
});

await step("Rename in place", async () => {
    await menu("a.txt", "rename");
    // The name is selected up to its ending, as a file manager does: here the whole of it is replaced.
    await page.locator('[data-testid="name-field"]').waitFor({ timeout: T });
    await page.press('[data-testid="name-field"]', "ControlOrMeta+a");
    await page.keyboard.type("notes.txt");
    await page.press('[data-testid="name-field"]', "Enter");
    await listed("notes.txt");
    await gone("a.txt");
});

await step("a row dragged onto a folder moves into it", async () => {
    await row("b.txt").dragTo(row("docs"));
    await gone("b.txt");
    await row("docs").locator("button", { hasText: "docs" }).click();
    await page.waitForURL((u) => u.pathname === `/@${A}/docs/`, { timeout: T });
    await listed("b.txt");
    await page.locator('[data-testid="path"] button', { hasText: "Your files" }).click();
    await listed("notes.txt");
    return "b.txt is in docs";
});

await step("Make a copy", async () => {
    await menu("notes.txt", "copy");
    await listed("notes copy.txt");
});

await step("Download: the bytes that were uploaded", async () => {
    const got = await downloaded("notes.txt");
    check(got.equals(NOTES), `${got.length} bytes, sha ${sha(got)}; uploaded ${NOTES.length}, sha ${sha(NOTES)}`);
    const copy = await downloaded("notes copy.txt");
    check(copy.equals(NOTES), "the copy's bytes are not the file's");
    return `${got.length} bytes, the same`;
});

await step("a file of 3 MiB: the strip shows it going and finishing", async () => {
    await page.setInputFiles('[data-testid="files-input"]', [{ name: "big.bin", mimeType: "application/octet-stream", buffer: BIG }]);
    await confirmUpload();
    const strip = page.locator('[data-testid="upload-row"][data-name="big.bin"]');
    await strip.waitFor({ state: "visible", timeout: T });
    const seen = new Set();
    let fuelled = false;
    const started = Date.now();
    while (Date.now() - started < 240000) {
        const state = await strip.getAttribute("data-state").catch(() => null);
        if (state) seen.add(`${state}: ${(await strip.innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 60)}`);
        if (state === "done") break;
        const text = (await strip.innerText().catch(() => "")).replace(/\s+/g, " ");
        if (/Could not finish: Your account does not have enough fuel to pay for this\./.test(text) && !fuelled) {
            // Said in plain words, in the strip, with Continue: the account is given fuel, and it goes on.
            fuelled = true;
            check(process.env.BUILD && process.env.CHAIN_DIR, "the account has too little fuel for a large file, and BUILD and CHAIN_DIR are not set to give it more");
            execFileSync(path.join(import.meta.dirname, "../../live/fuel.sh"), [process.env.BUILD, process.env.CHAIN_DIR, A], { encoding: "utf8" });
            await page.waitForTimeout(1500);
            await strip.locator("button", { hasText: "Continue" }).click();
        } else check(!(/Could not finish/.test(text) && /Continue/.test(text)), text); // (failed AGAIN: Continue is offered again. The words of the first failure may still show while the upload is going.)
        await page.waitForTimeout(250);
    }
    await shot("3-big-done");
    check((await strip.getAttribute("data-state")) === "done", `the upload did not finish: ${[...seen].join(" | ")}`);
    await listed("big.bin");
    check(/big\.bin 3\.0 MB file/.test((await row("big.bin").innerText()).replace(/\s+/g, " ")), "the row does not read 3.0 MB");
    return `${Math.round((Date.now() - started) / 1000)} s; ${[...seen].length} states seen${fuelled ? "; sign-up fuel was not enough: the strip said so, fuel was given, Continue finished it" : ""}`;
});

await step("Download of the large file, part by part: the same bytes", async () => {
    const got = await downloaded("big.bin");
    check(got.equals(BIG), `${got.length} bytes, sha ${sha(got)}; uploaded ${BIG.length}, sha ${sha(BIG)}`);
    return `${got.length} bytes, sha256 ${sha(got)}…`;
});

// 3 MiB of text that compresses to about half: more than one part of it is stored.
const TEXT = Buffer.from(crypto.randomBytes((3 << 20) / 2).toString("hex").replace(/(.{79})./g, "$1\n"));
await step("a text file of 3 MiB is stored compressed (more than 1 MiB of it), and the row says the size is the stored one", async () => {
    await page.setInputFiles('[data-testid="files-input"]', [{ name: "data.txt", mimeType: "text/plain", buffer: TEXT }]);
    const said = await confirmUpload();
    check(/Stored compressed as: 1\.\d MB/.test(said), `the dialog does not say what it is stored as: ${said}`);
    const strip = page.locator('[data-testid="upload-row"][data-name="data.txt"]');
    await strip.waitFor({ state: "visible", timeout: T });
    const started = Date.now();
    let fuelled = false;
    while (Date.now() - started < 240000 && (await strip.getAttribute("data-state").catch(() => null)) !== "done") {
        const text = (await strip.innerText().catch(() => "")).replace(/\s+/g, " ");
        if (/Could not finish: Your account does not have enough fuel to pay for this\./.test(text) && !fuelled) {
            fuelled = true;
            execFileSync(path.join(import.meta.dirname, "../../live/fuel.sh"), [process.env.BUILD, process.env.CHAIN_DIR, A], { encoding: "utf8" });
            await page.waitForTimeout(1500);
            await strip.locator("button", { hasText: "Continue" }).click();
        } else check(!(/Could not finish/.test(text) && /Continue/.test(text)), text); // (failed AGAIN: Continue is offered again. The words of the first failure may still show while the upload is going.)
        await page.waitForTimeout(250);
    }
    const done = (await strip.innerText()).replace(/\s+/g, " ");
    check(/Done, 3\.0 MB, stored compressed as 1\.\d MB/.test(done), `the strip reads: ${done}`);
    await listed("data.txt");
    const line = (await row("data.txt").innerText()).replace(/\s+/g, " ");
    check(/data\.txt 1\.\d MB stored text/.test(line), `the row reads: ${line}`);
    await shot("3b-compressed");
    return `${done}; ${line}`;
});

await step("the compressed file, fetched whole by its name in the page: sent as Brotli, and the bytes are the file's", async () => {
    const url = `${FILES}/@${A}/data.txt`;
    const got = await page.evaluate(async (url) => {
        const reply = await fetch(url);
        const bytes = new Uint8Array(await reply.arrayBuffer());
        const digest = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), (b) => b.toString(16).padStart(2, "0")).join("");
        return { status: reply.status, length: bytes.length, digest, encoding: reply.headers.get("content-encoding"), type: reply.headers.get("content-type"), vary: reply.headers.get("vary"), tag: reply.headers.get("etag") };
    }, url);
    const want = crypto.createHash("sha256").update(TEXT).digest("hex");
    check(got.status === 200 && got.length === TEXT.length && got.digest === want, `the page was given ${got.length} bytes, sha256 ${got.digest.slice(0, 16)}; the file is ${TEXT.length} bytes, sha256 ${want.slice(0, 16)}`);
    check(got.encoding === "br" && got.vary === "Accept-Encoding" && got.type === "text/plain; charset=utf-8", `Content-Encoding ${got.encoding}, Vary ${got.vary}, Content-Type ${got.type}`);
    // By its id (the tag): the stored bytes as they are, more than one part of them, which decompress to the file.
    const id = got.tag.replace(/"/g, "");
    const stored = await context.request.get(`${FILES}/ipfs/${id}`);
    const bytes = await stored.body();
    check(stored.status() === 200 && !stored.headers()["content-encoding"] && bytes.length > 1 << 20 && bytes.length < TEXT.length, `by id: ${stored.status()}, ${bytes.length} bytes, encoded ${stored.headers()["content-encoding"]}`);
    check(zlib.brotliDecompressSync(bytes).equals(TEXT), "the stored bytes do not decompress to the file");
    // A reader that does not take Brotli is told so, in a sentence.
    const plain = await context.request.get(url, { headers: { "Accept-Encoding": "gzip" } });
    check(plain.status() === 406 && /stored compressed \(Brotli\)/.test(await plain.text()), `without Brotli: ${plain.status()} ${(await plain.text()).slice(0, 80)}`);
    // As a command-line client has it, over the node's own socket (curl): the headers of the reply the node
    // sends from the rows of the stored chunks, with and without taking Brotli, and a range of the stored bytes.
    let viaCurl = "";
    if (process.env.CHAIN_DIR) {
        const curl = (...args) => {
            const out = `${work}/curl-${Date.now()}`;
            const head = execFileSync("curl", ["-sS", "--unix-socket", `${process.env.CHAIN_DIR}/socket`, "-H", "x-psibase-local: 1", "-D", "-", "-o", out, ...args, `http://ipfs.${root.split(":")[0]}/@${A}/data.txt`], { encoding: "utf8" });
            return { head, status: Number(head.split(" ")[1]), of: (name) => head.match(new RegExp(`^${name}: (.*)$`, "im"))?.[1]?.trim(), body: fs.readFileSync(out) };
        };
        const whole = curl("-H", "Accept-Encoding: br");
        check(whole.status === 200 && whole.of("Content-Encoding") === "br" && whole.of("Vary") === "Accept-Encoding", `curl, taking Brotli: ${whole.head.split("\r\n").slice(0, 12).join(" | ")}`);
        check(Number(whole.of("Content-Length")) === bytes.length && whole.body.equals(bytes), `curl was sent ${whole.body.length} bytes (Content-Length ${whole.of("Content-Length")}); ${bytes.length} are stored`);
        check(zlib.brotliDecompressSync(whole.body).equals(TEXT), "what curl was sent does not decompress to the file");
        const none = curl();
        check(none.status === 406 && none.of("Vary") === "Accept-Encoding" && !none.of("Content-Encoding"), `curl, not taking Brotli: ${none.head.split("\r\n").slice(0, 8).join(" | ")}`);
        const range = curl("-H", "Accept-Encoding: br", "-H", `Range: bytes=${(1 << 20) - 50}-${(1 << 20) + 49}`);
        check(range.status === 206 && range.body.equals(bytes.subarray((1 << 20) - 50, (1 << 20) + 50)), `a range of the stored bytes across a part's end: ${range.status}, ${range.body.length} bytes`);
        viaCurl = `; curl with "Accept-Encoding: br": 200, Content-Encoding: br, Content-Length: ${whole.of("Content-Length")}; without: 406; a range across the end of the first part: 206`;
    }
    // And Download, in the row's menu: the file itself.
    const kept = await downloaded("data.txt");
    check(kept.equals(TEXT), `Download gave ${kept.length} bytes, sha ${sha(kept)}; the file is ${TEXT.length}, sha ${sha(TEXT)}`);
    await menu("data.txt", "unpin");
    await page.waitForFunction(() => !document.querySelector('[data-testid="confirm-unpin"]')?.disabled, null, { timeout: T });
    await page.click('[data-testid="confirm-unpin"]');
    await gone("data.txt");
    return `${TEXT.length} bytes, sha256 ${want.slice(0, 16)}…, from ${bytes.length} stored (${id.slice(0, 12)}…); without Brotli: 406${viaCurl}`;
});

await step("Copy link: the address by name, of a small file and of a large one; and by content", async () => {
    await menu("notes.txt", "link");
    await page.waitForFunction(() => /Link copied\.$/.test(document.querySelector('[data-name="notes.txt"] [data-testid="row-note"]')?.textContent ?? ""), null, { timeout: T });
    const link = await copied();
    check(link === `${FILES}/@${A}/notes.txt`, `the link is ${link}`);
    const small = await context.request.get(link);
    check(small.status() === 200 && (await small.body()).equals(NOTES), `the link answers ${small.status()}`);
    await menu("big.bin", "link");
    await page.waitForFunction(() => /Link copied\.$/.test(document.querySelector('[data-name="big.bin"] [data-testid="row-note"]')?.textContent ?? ""), null, { timeout: T });
    const bigLink = await copied();
    check(bigLink === `${FILES}/@${A}/big.bin`, `the large file's link is ${bigLink}`);
    const big = await context.request.get(bigLink);
    check(big.status() === 200 && (await big.body()).equals(BIG), `the large file's link answers ${big.status()}`);
    await menu("notes.txt", "content");
    await page.waitForTimeout(300);
    const byContent = await copied();
    check(byContent.startsWith(`${FILES}/ipfs/b`), `the link by content is ${byContent}`);
    // By content: the bytes AS STORED, which is what the id names. This file is stored compressed (Brotli).
    const same = await context.request.get(byContent);
    check(same.status() === 200 && !same.headers()["content-encoding"], `the link by content answers ${same.status()}, encoded ${same.headers()["content-encoding"]}`);
    check(zlib.brotliDecompressSync(await same.body()).equals(NOTES), "the stored bytes do not decompress to the file");
    return `small file's link: 200; large file's link: ${big.status()}, ${BIG.length} bytes`;
});

await step("a site folder, uploaded whole into `site`: one switch", async () => {
    await page.click('[data-testid="new-folder"]');
    await page.fill('[data-testid="name-field"]', "site");
    await page.press('[data-testid="name-field"]', "Enter");
    await listed("site");
    await row("site").locator("button", { hasText: "site" }).click();
    await page.waitForSelector('[data-testid="site-banner"]', { timeout: T });
    const banner = await words('[data-testid="site-banner"]');
    check(/This folder is your website\./.test(banner), banner);
    const href = await page.getAttribute('[data-testid="open-site"]', "href");
    check(href === `https://${A}.${root}/`, `Open site leads to ${href}`);
    await page.setInputFiles('[data-testid="folder-input"]', `${work}/mysite`);
    await page.waitForSelector('[data-testid="upload-dialog"]', { timeout: T });
    const title = await words('[data-testid="upload-dialog"] h2');
    check(title === 'Add the folder "mysite" to "site"', `the dialog is titled: ${title}`);
    check(await page.locator('[data-testid="upload-dialog"] input[name="where"] >> nth=1').isChecked(), "in place of the site is not the choice offered first");
    await confirmUpload();
    await listed("index.html");
    await listed("css");
    check((await rows()).join(",") === "css,index.html", `site holds: ${await rows()}`);
    await row("css").locator("button", { hasText: "css" }).click();
    await listed("main.css");
    check(/live/.test(await words('[data-testid="tree-folder"][data-path="/site"]')), "the tree does not mark site live");
    await shot("4-site");
    const index = await context.request.get(`${FILES}/@${A}/site/index.html`);
    check(index.status() === 200 && (await index.body()).equals(INDEX), `the site's index answers ${index.status()}`);
    return banner.slice(0, 80);
});

await step("files dropped on the list are asked about and added", async () => {
    await page.locator('[data-testid="path"] button', { hasText: "site" }).click();
    await listed("index.html");
    await page.evaluate(() => {
        const data = new DataTransfer();
        data.items.add(new File(["dropped onto the list\n"], "dropped.txt", { type: "text/plain" }));
        const target = document.querySelector('[data-testid="drop-target"]');
        for (const type of ["dragenter", "dragover", "drop"])
            target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data }));
    });
    const said = await confirmUpload();
    check(/Add 1 file to "site"/.test(said), said);
    await listed("dropped.txt");
});

await step("Unpin, through its dialog: what leaves and the storage released", async () => {
    await page.locator('[data-testid="path"] button', { hasText: "Your files" }).click();
    await listed("notes copy.txt");
    await menu("notes copy.txt", "unpin");
    await page.waitForSelector('[data-testid="unpin-dialog"]', { timeout: T });
    await page.waitForFunction(() => !document.querySelector('[data-testid="confirm-unpin"]')?.disabled, null, { timeout: T });
    const said = await words('[data-testid="unpin-dialog"]');
    check(/Unpin "notes copy\.txt"\?/.test(said) && /Storage released:/.test(said), said);
    check(!/efund: \d/.test(said), `the dialog shows a raw refund: ${said}`);
    await shot("5-unpin");
    await page.click('[data-testid="confirm-unpin"]');
    await gone("notes copy.txt");
    check((await rows()).join(",") === "big.bin,docs,notes.txt,site", `the list is: ${await rows()}`);
    const no = await refused();
    check(no.length === 0, `the content policy refused: ${no.join(" | ")}`);
    return said.replace(/^.*?(Storage released)/, "$1").slice(0, 120);
});

await step("a reload shows the same files (they are the chain's, not the page's)", async () => {
    await page.reload();
    await listed("notes.txt");
    check((await rows()).join(",") === "big.bin,docs,notes.txt,site", `the list is: ${await rows()}`);
});

// ---- a second account ----
({ context, page, device } = await enter());

await step("a second account sees the first one's files, read-only", async () => {
    await signUp(B, `${FILES}/`);
    await page.goto(`${FILES}/@${A}/`);
    await listed("notes.txt");
    check((await rows()).join(",") === "big.bin,docs,notes.txt,site", `the list is: ${await rows()}`);
    check(new RegExp(`${A}'s files`).test(await words('[data-testid="path"]')), "the path line does not name whose files these are");
    for (const id of ["new-folder", "upload-files", "upload-folder", "uploads-strip"])
        check((await page.locator(`[data-testid="${id}"]`).count()) === 0, `${id} is shown on somebody else's files`);
    check(!/Drop files or folders here/.test(await words("main")), "a place to drop files is shown");
    await row("notes.txt").locator('[data-testid="row-menu"]').click();
    const items = await page.locator('[role="menuitem"]').allInnerTexts();
    await page.keyboard.press("Escape");
    check(items.join(" · ") === "Download · Copy link · Copy link by content", `the menu is: ${items.join(" · ")}`);
    check((await row("notes.txt").getAttribute("draggable")) !== "true", "a row can be dragged");
    await shot("6-read-only");
    return `${B} sees ${await rows()}`;
});

await step("and can download them", async () => {
    const got = await downloaded("notes.txt");
    check(got.equals(NOTES), "the bytes are not the file's");
    await row("site").locator("button", { hasText: "site" }).click();
    await page.waitForSelector('[data-testid="site-banner"]', { timeout: T });
    check(new RegExp(`This folder is ${A}'s website`).test(await words('[data-testid="site-banner"]')), await words('[data-testid="site-banner"]'));
    await listed("index.html");
});

await step("a folder that is not there says so, and leads to the account's files", async () => {
    await page.goto(`${FILES}/@${A}/drafts/`);
    await page.waitForSelector('[data-testid="nothing-there"]', { timeout: T });
    check(new RegExp(`${A} has nothing named "drafts" here`).test(await words('[data-testid="nothing-there"]')), await words('[data-testid="nothing-there"]'));
    await page.locator('[data-testid="nothing-there"] button').click();
    await listed("notes.txt");
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
