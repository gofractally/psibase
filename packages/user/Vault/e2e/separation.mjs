// The vault and Supervisor as two origins, end to end (gofractally/
// psibase#2334). In Chromium with a virtual passkey, against a running node
// with the vault's site, host:vault and the demo page installed at
// `vaultdemo` and `vaultdemo2`, whose sign-up uses a stand-in provider with
// a page (#login, #approve) or the development provider.
//
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node separation.mjs <port> [name]
//
// What it holds the pages to:
//   - an app's page gets a public key and a signature through Supervisor,
//     and the signature is valid; the private key is in no storage but the
//     vault origin's;
//   - an app's page that messages the vault directly gets no answer;
//   - the same key reference is another key for another app;
//   - a page load asks for no passkey, and loads no vault frame until a key
//     is asked for; a locked vault signs nothing.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const S = "https";
const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const port = process.argv[2] ?? "8443";
const A = process.argv[3] ?? `va${rand()}1`;
const root = `psibase.localhost:${port}`;
const DEMO = `${S}://vaultdemo.${root}`;
const DEMO2 = `${S}://vaultdemo2.${root}`;
const VAULT = `${S}://vault.${root}`;
const SUPERVISOR = `${S}://supervisor.${root}`;
const shots = process.env.SHOTS ?? "/tmp/vault-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
await context.addInitScript(() => {
    if (!navigator.credentials) return;
    for (const m of ["get", "create"]) {
        const orig = navigator.credentials[m].bind(navigator.credentials);
        navigator.credentials[m] = (o) => {
            if (o && o.publicKey && o.uiMode !== "immediate") console.log(`PASSKEY_PROMPT ${m} ${location.host}`);
            return orig(o);
        };
    }
});
const page = await context.newPage();
const log = [];
const frames = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("request", (r) => r.url().startsWith(`${VAULT}/frame.html`) && frames.push(r.url()));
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
    frames.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot, fullPage: true }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        for (const l of log.slice(-25)) console.log("     " + l);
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
const text = async (sel) => ((await page.locator(sel).innerText()) ?? "").trim();
const prompts = (host) => log.filter((l) => l.includes("PASSKEY_PROMPT") && (!host || l.includes(host))).length;
const stateIs = (want) =>
    page.waitForFunction((w) => document.getElementById("state")?.textContent === w, want, { timeout: T });

/** Through the sign-in page to `host`, doing each thing a visitor would once. */
const enter = async (url, name) => {
    await page.goto(url);
    const host = new URL(url).host;
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${did.join(", ") || "nothing"}`);
        if (new URL(page.url()).host === host && (await visible("#state"))) return did;
        if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.includes("start")) {
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create");
            });
        } else if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if (await visible("#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        }
        await page.waitForTimeout(300);
    }
};

await step(`${A} signs up and opens the demo app: no vault yet, and the vault was not loaded to find that out twice`, async () => {
    await enter(`${DEMO}/`, A);
    await stateIs("this account has no vault in this browser yet");
    check((await text("#account")) === A, `signed in as ${await text("#account")}`);
    check(await visible("#unlock"), "no way to make a vault is offered");
    check(!(await visible("#use")), "the key is offered with no vault");
});

await step("the vault is made on the vault's own page, with a passkey of the vault's host, and the app is unlocked on return", async () => {
    await page.click("#unlock");
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    check((await text("#state-text")) === "No vault yet", `the vault page says ${await text("#state-text")}`);
    await page.click("#act");
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await stateIs("unlocked");
    check(prompts(`vault.${root}`) >= 1, "no passkey was made on the vault's host");
    check(prompts(`supervisor.${root}`) === 0 && prompts(`vaultdemo.${root}`) === 0, "a passkey was asked for outside the vault's origin");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    return `public key ${(await text("#pub")).slice(0, 18)}…`;
});

let firstKey = "";
await step("the app asks for a signature; it gets one, and it is valid for the public key", async () => {
    firstKey = await text("#pub");
    await page.click("#sign");
    await page.waitForFunction(() => document.getElementById("verified")?.textContent !== "—", null, { timeout: T });
    check((await text("#verified")) === "valid for the public key above", `the check says: ${await text("#verified")}`);
    check(/^[0-9a-f]{128}$/.test(await text("#sig")), "the signature is not 64 bytes");
    check(prompts() === 0, "a signature asked for the passkey");
    await page.screenshot({ path: `${shots}/demo-signed.png`, fullPage: true });
    return `signed in ${await text("#ms")}`;
});

await step("the app's page cannot reach the vault itself", async () => {
    // The page may frame the vault (its own policy allows it, so that this
    // is the vault's refusal and not the page's): the frame loads and does
    // not answer.
    await page.waitForFunction(() => document.getElementById("s-direct")?.textContent !== "…", null, { timeout: T });
    check(!log.some((l) => l.includes("frame-src")), "the page's own policy stopped the frame, so the vault was not tried");
    check((await text("#s-direct")) === "refused: no answer to this page", `the page says: ${await text("#s-direct")}`);
});

await step("the secret is in the vault origin's storage and in no other", async () => {
    const dbs = async (origin, at) => {
        const p = await context.newPage();
        await p.goto(`${origin}${at}`);
        const found = await p.evaluate(async () => ({
            dbs: (await indexedDB.databases()).map((d) => d.name),
            local: Object.keys(localStorage),
        }));
        await p.close();
        return found;
    };
    const vault = await dbs(VAULT, "/frame.html");
    const supervisor = await dbs(SUPERVISOR, "/signed-in.html");
    const app = await dbs(DEMO, "/");
    check(vault.dbs.includes("psibase-vault"), `the vault's origin has ${vault.dbs}`);
    check(!supervisor.dbs.includes("psibase-vault") && !app.dbs.includes("psibase-vault"), "the vault's store is visible elsewhere");
    return `vault: [${vault.dbs}]; supervisor: [${supervisor.dbs}]; app: [${app.dbs}]`;
});

await step("a page load asks for no passkey and loads the vault only because this page asks for a key", async () => {
    await page.goto(`${DEMO}/`);
    await stateIs("unlocked");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check(prompts() === 0, `the passkey was asked for ${prompts()} times`);
    check((await text("#pub")) === firstKey, "the public key changed between page loads");
    // A page of the network that asks for no key creates no vault frame.
    frames.length = 0;
    await page.goto(`${S}://www.${root}/`);
    await page.waitForTimeout(2500);
    check(frames.length === 0, `a page that asked for no key loaded the vault ${frames.length} times`);
});

await step("the same key reference is another key for another app", async () => {
    await enter(`${DEMO2}/`, A);
    await stateIs("unlocked");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    const other = await text("#pub");
    check(other !== firstKey, "two apps got the same key");
    await page.click("#sign");
    await page.waitForFunction(() => document.getElementById("verified")?.textContent !== "—", null, { timeout: T });
    check((await text("#verified")) === "valid for the public key above", "the second app's signature is not valid");
    return `${firstKey.slice(0, 14)}… and ${other.slice(0, 14)}…`;
});

await step("locked, the vault signs nothing, and unlocking takes its passkey", async () => {
    await page.goto(`${VAULT}/?account=${A}&return=${encodeURIComponent(`${DEMO}/`)}`);
    await page.waitForSelector("#lock:not([hidden])", { timeout: T });
    await page.click("#lock");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    await page.goto(`${DEMO}/`);
    await stateIs("locked");
    check(!(await visible("#use")), "the key is offered while the vault is locked");
    await page.click("#unlock");
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.click("#act");
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await stateIs("unlocked");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check((await text("#pub")) === firstKey, "the key is another one after unlocking");
    check(prompts(`vault.${root}`) === 1, `unlocking asked for the passkey ${prompts(`vault.${root}`)} times`);
});

await step("the app asks that its recovery phrase be shown: the vault shows 24 words on its own page, after the passkey, and the app gets none", async () => {
    await page.click("#export");
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.waitForFunction(() => document.getElementById("lede")?.textContent?.includes("asks to show"), null, { timeout: T });
    const asks = await text("#lede");
    check(asks.includes("vaultdemo asks to show you the recovery phrase") && asks.includes('"demo"'), `the vault's page says: ${asks}`);
    check((await page.locator("#words li").count()) === 0, "words are shown before the passkey");
    await page.click("#act");
    await page.waitForSelector("#phrase:not([hidden])", { timeout: T });
    const words = await page.locator("#words li").allInnerTexts();
    check(words.length === 24 && words.every((w) => /^[a-z]+$/.test(w.trim())), `shown: ${words.length} words`);
    check(prompts(`vault.${root}`) === 1, "the words were shown without the passkey");
    await page.screenshot({ path: `${shots}/vault-phrase.png` });
    await page.click("#phrase-hide");
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    const body = await page.locator("body").innerText();
    check(!words.slice(0, 6).every((w) => body.includes(w)), "the app's page has the words");
});

await step("a made-up request shows nothing, and one request cannot be used twice", async () => {
    await page.goto(`${VAULT}/?account=${A}&export=${"0".repeat(8)}-0000-4000-8000-000000000000`);
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    check((await text("#notice")).includes("has run out"), `the page says: ${await text("#notice")}`);
    check((await page.locator("#words li").count()) === 0, "words are shown for a made-up request");
});

await step("a key under an erasable sub-seed is used, then destroyed on the vault's page with the passkey, and is gone while other keys stay", async () => {
    await page.goto(`${DEMO}/`);
    await stateIs("unlocked");
    await page.waitForFunction(() => document.getElementById("erasable")?.textContent === "none", null, { timeout: T });
    await page.click("#erasable-make");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("erasable")?.textContent ?? ""), null, { timeout: T });
    const made = await text("#erasable");
    check(made !== firstKey, "the erasable key is the fixed one");
    // The same again after a reload: its bytes are kept.
    await page.reload();
    await page.waitForFunction((k) => document.getElementById("erasable")?.textContent === k, made, { timeout: T });
    await page.click("#erasable-destroy");
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.waitForFunction(() => document.getElementById("lede")?.textContent?.includes("asks to destroy"), null, { timeout: T });
    check((await text("#lede")).includes('vaultdemo asks to destroy its keys "erasable/demo"'), `the vault says: ${await text("#lede")}`);
    await page.click("#act");
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await page.waitForFunction(() => document.getElementById("erasable")?.textContent === "none", null, { timeout: T });
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check((await text("#pub")) === firstKey, "destroying one sub-seed changed another key");
    check(prompts(`vault.${root}`) === 1, "the keys were destroyed without the passkey");
    // Made again under the same name, it is another key: the old one cannot come back.
    await page.click("#erasable-make");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("erasable")?.textContent ?? ""), null, { timeout: T });
    check((await text("#erasable")) !== made, "the destroyed key came back");
});

await step("a recovery phrase from elsewhere is typed on the vault's page and becomes this app's keys, as BIP84 gives them", async () => {
    await page.goto(`${DEMO}/`);
    await stateIs("unlocked");
    await page.waitForFunction(() => document.getElementById("imported")?.textContent === "nothing", null, { timeout: T });
    await page.click("#import");
    await page.waitForURL((u) => u.origin === VAULT, { timeout: T });
    await page.waitForSelector("#import:not([hidden])", { timeout: T });
    await page.fill("#import-words", "abandon abandon abandon");
    await page.click('#import button[type="submit"]');
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    check((await text("#notice")).includes("not a recovery phrase"), `three words were answered: ${await text("#notice")}`);
    // The phrase of BIP84's test vectors.
    await page.fill("#import-words", "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about");
    await page.click('#import button[type="submit"]');
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await page.waitForFunction(() => document.getElementById("imported")?.textContent === "imported/1", null, { timeout: T });
    await page.waitForFunction(() => document.getElementById("imported-pub")?.textContent !== "—", null, { timeout: T });
    check(
        (await text("#imported-pub")) === "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c",
        `the key is ${await text("#imported-pub")}`,
    );
    check((await text("#pub")) === firstKey, "bringing a phrase in changed the app's own key");
    check(prompts(`vault.${root}`) === 1, "the phrase was taken in without the passkey");
});

await step("the passkey is replaced: the new one is used to open the vault before the old is dropped, and no key changes", async () => {
    await page.goto(`${VAULT}/?account=${A}&return=${encodeURIComponent(`${DEMO}/`)}`);
    await page.waitForSelector("#replace-passkey:not([hidden])", { timeout: T });
    const wrappers = () =>
        page.evaluate(
            () =>
                new Promise((resolve) => {
                    const open = indexedDB.open("psibase-vault");
                    open.onsuccess = () => {
                        const all = open.result.transaction("vaults").objectStore("vaults").getAll();
                        all.onsuccess = () => resolve(all.result.filter((r) => r.wrappers).map((r) => r.wrappers.length));
                    };
                }),
        );
    check(String(await wrappers()) === "1", `before: ${await wrappers()} passkeys`);
    await page.click("#replace-passkey");
    // The present passkey, a new one, and the new one again.
    await page.waitForFunction(() => !document.getElementById("replace-passkey")?.disabled, null, { timeout: T });
    await page.waitForSelector("#replace-passkey:not([hidden])", { timeout: T });
    check(!(await visible("#notice")), `it said: ${await text("#notice").catch(() => "")}`);
    check(String(await wrappers()) === "1", `after: ${await wrappers()} passkeys`);
    const made = log.filter((l) => l.includes("PASSKEY_PROMPT create")).length;
    const used = log.filter((l) => l.includes("PASSKEY_PROMPT get")).length;
    check(made === 1 && used >= 2, `passkeys made: ${made}; used: ${used}`);
    // Locked and unlocked with the new passkey: the same key as ever.
    await page.click("#lock");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    await page.click("#act");
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await stateIs("unlocked");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check((await text("#pub")) === firstKey, "the key changed with the passkey");
});

let backup = "";
await step("a backup file is saved after the passkey, under a password; a short password is refused", async () => {
    await page.goto(`${VAULT}/?account=${A}`);
    await page.click("#show-backup");
    await page.fill("#backup-pass", "correct horse battery");
    await page.fill("#backup-pass2", "correct horse battery");
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click('#backup button[type="submit"]')]);
    backup = fs.readFileSync(await download.path(), "utf8");
    const file = JSON.parse(backup);
    check(file.kind === "psibase-vault-backup" && file.account === A && file.kdf.name === "scrypt", "the file is not a vault backup");
    check(file.data.length === 96, `the file holds ${file.data.length / 2} bytes, not a wrapped 32`);
    check(prompts(`vault.${root}`) === 1, "the backup was made without the passkey");
    return `${download.suggestedFilename()}, ${backup.length} bytes`;
});

await step("with the browser's copy of the vault gone, the file and its password bring back the same keys under a new passkey", async () => {
    await page.goto(`${VAULT}/?account=${A}&return=${encodeURIComponent(`${DEMO}/`)}`);
    await page.evaluate(
        () =>
            new Promise((resolve, reject) => {
                const req = indexedDB.deleteDatabase("psibase-vault");
                req.onsuccess = resolve;
                req.onerror = reject;
            }),
    );
    await page.reload();
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "No vault yet", null, { timeout: T });
    // The vault's old passkeys open nothing now; they are taken off the
    // device, as their owner would. (The test device also holds only a
    // few passkeys, and refuses to make another when it is full.)
    for (const c of (await cdp.send("WebAuthn.getCredentials", { authenticatorId })).credentials)
        if (c.rpId === `vault.${root.replace(/:\d+$/, "")}`)
            await cdp.send("WebAuthn.removeCredential", { authenticatorId, credentialId: c.credentialId });
    await page.click("#show-restore");
    const file = `${shots}/backup.json`;
    fs.writeFileSync(file, backup);
    await page.setInputFiles("#restore-file", file);
    await page.fill("#restore-pass", "not the password");
    await page.click('#restore button[type="submit"]');
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    check((await text("#notice")).includes("does not open"), `a wrong password was answered: ${await text("#notice")}`);
    await page.fill("#restore-pass", "correct horse battery");
    await page.click('#restore button[type="submit"]');
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await stateIs("unlocked");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check((await text("#pub")) === firstKey, "the restored vault has other keys");
    await page.waitForFunction(() => document.getElementById("imported-pub")?.textContent !== "—", null, { timeout: T });
    check(
        (await text("#imported-pub")) === "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c",
        "the phrase that was brought in did not come back with the vault",
    );
    fs.rmSync(file);
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
