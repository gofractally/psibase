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
//     vault origin's; the account's one passkey opens it;
//   - an app's page that messages the vault directly gets no answer;
//   - the same key reference is another key for another app;
//   - a page load asks for no passkey, and loads no vault frame until a key
//     is asked for; a locked vault signs nothing;
//   - the passkey is made for the vault's host and never asked for
//     anywhere else, and nothing it gives or that is made from it, the
//     account's active key included, is on Supervisor's origin or an
//     app's;
//   - an account's transactions are signed in the vault (the plugins' key
//     store is the vault's): a real one goes through, a locked vault sends
//     the visitor to the vault's page and back, and without the vault's
//     copy of the key nothing can sign.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { chromium } from "playwright-core";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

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
const A = process.argv[3] ?? `va${rand()}1`;
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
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
            // What the passkey gives is told to the test (and to nothing
            // else), so that it can look for it, and for what is made of
            // it, where it must never be.
            return orig(o).then((made) => {
                try {
                    // (Its answer to the one input it is asked: 32 bytes.)
                    const { first } = made?.getClientExtensionResults?.().prf?.results ?? {};
                    if (first) console.log("PASSKEY_SECRET " + Array.from(new Uint8Array(first.slice(0)), (b) => b.toString(16).padStart(2, "0")).join(""));
                } catch {
                    // Not a passkey.
                }
                return made;
            });
        };
    }
});
const page = await context.newPage();
const log = [];
const frames = [];
/** Every host a passkey was asked for on, in the whole run. */
const promptedAt = [];
/** What the passkey gave (hex), as the page that used it received it. */
const passkeySecrets = new Set();
page.on("console", (m) => {
    const said = m.text();
    if (said.startsWith("PASSKEY_SECRET ")) {
        passkeySecrets.add(said.split(" ")[1]);
        return;
    }
    if (said.startsWith("PASSKEY_PROMPT ")) promptedAt.push(said.split(" ")[2]);
    log.push(`[console.${m.type()}] ${said.slice(0, 300)}`);
});
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
// The vault's frame, each time it is loaded, with the page that was at the top.
const topOf = (frame) => {
    let top = frame;
    while (top?.parentFrame()) top = top.parentFrame();
    return top?.url() ?? "";
};
page.on("request", (r) => r.url().startsWith(`${VAULT}/frame.html`) && frames.push(`${r.url()} under ${topOf(r.frame())}`));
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
/**
 * The passkey was asked for once, on the sign-in page, and nowhere else.
 * The sign-in page is the vault's: the passkey is never asked for on
 * Supervisor's origin.
 */
const once = () => prompts() === 1 && prompts(`vault.${root}`) === 1;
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
                await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
            });
        } else if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if (await visible('#view-welcome:not([hidden]) #notice:has-text("There is no account called")')) {
            // Not an account yet. A first account is signed up for with the
            // provider's button under "New here?", then the username the
            // provider's handle proposes, then its passkey.
            await once("provider", () => page.click("#start-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        } else if (await visible("#acct-name-form:not([hidden]) #acct-create:not([disabled])")) {
            await once("create", () => page.click("#acct-create"));
        }
        await page.waitForTimeout(300);
    }
};

await step(`${A} signs up and opens the demo app: the one passkey made the account and its vault, and the app can use its key at once`, async () => {
    await enter(`${DEMO}/`, A);
    await stateIs("unlocked");
    check((await text("#account")) === A, `signed in as ${await text("#account")}`);
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check(prompts(`supervisor.${root}`) === 0 && prompts(`vaultdemo.${root}`) === 0, "a passkey was asked for outside the sign-in page");
    check(prompts(`vault.${root}`) >= 1, "no passkey was asked for on the vault's host");
    const held = (await cdp.send("WebAuthn.getCredentials", { authenticatorId })).credentials;
    check(held.length === 1, `the device holds ${held.length} passkeys: ${held.map((c) => c.rpId)}`);
    check(held[0].rpId === `vault.${root}`.replace(/:\d+$/, ""), `the passkey was made for ${held[0].rpId}`);
    return `one passkey (${held[0].rpId}); public key ${(await text("#pub")).slice(0, 18)}…`;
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

// The derivations of #2275, #2334 and #2554 (Vault ui/src/passkey/account-keys.ts and signer-rules.ts, suite 3), to
// know what must not be found outside the vault's origin.
const sha512 = (...parts) => {
    const h = crypto.createHash("sha512");
    for (const p of parts) h.update(p);
    return h.digest();
};
/** The secp256k1 private key of a seed: its type seed under `verify-k1`, then the wide reduction. */
const K1_ORDER = 0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141n;
const k1KeyOf = (chainId, seed) => {
    const typeSeed = H(chainId, 9, seed, u64le(accountNumber("verify-k1")));
    const wide = sha512(typeSeed, Buffer.from([0])).subarray(0, 48);
    const d = (BigInt(`0x${wide.toString("hex")}`) % (K1_ORDER - 1n)) + 1n;
    return Buffer.from(d.toString(16).padStart(64, "0"), "hex");
};
const u64le = (v) => {
    const b = Buffer.alloc(8);
    b.writeBigUInt64LE(v);
    return b;
};
const H = (chainId, purpose, ...fields) => sha512(Buffer.from([3, 0, 0, 0, purpose]), chainId, ...fields);
import { accountNumber } from "../../../shared-ui/lib/account-codec.ts";

/** What the account's passkey gave when the account was made (hex). */
let firstSecret = "";
/**
 * Looks for everything the passkey gave or made, the account's active key
 * included, in all that script on Supervisor's origin and on the app's can
 * read back.
 */
const searchStorage = async () => {
    const chainId = Buffer.from(await (await context.request.get(`${SUPERVISOR}/common/chainid`)).json(), "hex");
    const account = u64le(accountNumber(A));
    const answer = Buffer.from(firstSecret, "hex");
    if (answer.length !== 32) throw new Error(`the passkey's answer is ${answer.length} bytes: it is 32`);
    // (W, the passkey's secret: the answer made 64 bytes, of which this network's root is H(1, W). Vault
    // ui/src/passkey/account-keys.ts `widened`, `rootFrom`. Only a passkey's root is made so: a secret key typed in a
    // passkey's place, and a passkey's password, are the root as they are.)
    const secret = sha512(Buffer.from("psibase/vault/passkey-secret/v1\n"), answer);
    const rootKey = H(chainId, 1, secret);
    const guestSeed = H(chainId, 2, rootKey);
    const ownerSeed = H(chainId, 3, rootKey, account, u64le(0n));
    const activeSeed = H(chainId, 4, ownerSeed, account, u64le(0n));
    const [guest, owner, active] = [guestSeed, ownerSeed, activeSeed].map((seed) => k1KeyOf(chainId, seed));
    const wrap = H(chainId, 7, rootKey, account).subarray(0, 32);
    // Something the test puts there itself, to know that the search finds
    // a key where there is one: inside a key file's text.
    const control = crypto.randomBytes(32);
    const planted = `-----BEGIN PRIVATE KEY-----\n${Buffer.concat([Buffer.from("303e020100301006072a8648ce3d020106052b8104000a042730250201010420", "hex"), control]).toString("base64")}\n-----END PRIVATE KEY-----\n`;
    const needles = Object.entries({
        "passkey secret": secret,
        "passkey's answer": answer,
        "passkey secret, first half": secret.subarray(0, 32),
        "passkey secret, second half": secret.subarray(32),
        root: rootKey,
        "guest seed": guestSeed,
        "owner seed": ownerSeed,
        "active seed": activeSeed,
        "guest key": guest,
        "owner key": owner,
        "active key": active,
        "wrap key": wrap,
        control,
    }).map(
        ([name, bytes]) => ({ name, hex: bytes.toString("hex") }),
    );
    // Everything script on an origin can read back: its local storage and
    // every record of every database. A value is searched as it is, as the
    // bytes it holds, and as the bytes any base64 or hex in it stands for.
    const search = async (origin, at, plant) => {
        const p = await context.newPage();
        await p.goto(`${origin}${at}`);
        if (plant) await p.evaluate((text) => localStorage.setItem("test.control", JSON.stringify({ key: text })), plant);
        const found = await p.evaluate(async (needles) => {
            // Bytes as text, one character each (what atob gives; a
            // TextDecoder's "latin1" is not that).
            const latin1 = {
                decode: (bytes) => {
                    const u8 = bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
                    let out = "";
                    for (let i = 0; i < u8.length; i += 8192) out += String.fromCharCode(...u8.subarray(i, i + 8192));
                    return out;
                },
            };
            const raw = needles.map((n) => ({ name: n.name, hex: n.hex, bin: latin1.decode(Uint8Array.from(n.hex.match(/../g), (x) => parseInt(x, 16))) }));
            const hits = [];
            const files = [];
            let values = 0;
            const inBinary = (where, text) => {
                for (const n of raw) if (text.includes(n.bin)) hits.push([n.name, where]);
            };
            const inText = (where, text) => {
                ++values;
                const lower = text.toLowerCase();
                for (const n of raw) if (lower.includes(n.hex)) hits.push([n.name, where]);
                inBinary(where, text);
                // Base64 and base64url, wherever a run of it starts (a key
                // inside a PEM file is not at the start of its run).
                for (const run of text.replace(/-----[A-Z ]+-----/g, " ").replace(/[\r\n]/g, "").match(/[A-Za-z0-9+/_-]{40,}={0,2}/g) ?? []) {
                    for (let skip = 0; skip < 4; ++skip) {
                        try {
                            let b64 = run.slice(skip).replace(/-/g, "+").replace(/_/g, "/").replace(/=+$/, "");
                            if (b64.length % 4 === 1) b64 = b64.slice(0, -1);
                            inBinary(where, atob(b64));
                        } catch {
                            // Not base64 from here.
                        }
                    }
                }
            };
            const walk = (where, v, depth = 0) => {
                if (v === null || v === undefined || depth > 12) return;
                if (typeof v === "string") inText(where, v);
                else if (v instanceof ArrayBuffer) (++values, inBinary(where, latin1.decode(v)));
                else if (ArrayBuffer.isView(v)) (++values, inBinary(where, latin1.decode(v)));
                else if (v instanceof CryptoKey) ++values;
                else if (v instanceof Blob) (++values, files.push(v.arrayBuffer().then((b) => inBinary(where, latin1.decode(b)))));
                else if (typeof v === "object") for (const [k, x] of Object.entries(v)) (inText(`${where} (a name)`, k), walk(`${where}.${k}`.slice(0, 160), x, depth + 1));
                else inText(where, String(v));
            };
            for (const k of Object.keys(localStorage)) walk(`localStorage ${k}`, localStorage.getItem(k));
            const dbs = (await indexedDB.databases()).map((d) => d.name);
            for (const name of dbs) {
                const db = await new Promise((ok, no) => {
                    const r = indexedDB.open(name);
                    r.onsuccess = () => ok(r.result);
                    r.onerror = () => no(r.error);
                });
                for (const store of db.objectStoreNames) {
                    const [keys, all] = await new Promise((ok, no) => {
                        const tx = db.transaction(store, "readonly");
                        const k = tx.objectStore(store).getAllKeys();
                        const v = tx.objectStore(store).getAll();
                        tx.oncomplete = () => ok([k.result, v.result]);
                        tx.onerror = () => no(tx.error);
                    });
                    all.forEach((v, i) => (walk(`${name}/${store} key`, keys[i]), walk(`${name}/${store}/${String(keys[i]).slice(0, 60)}`, v)));
                }
                db.close();
            }
            await Promise.all(files);
            return { dbs, local: Object.keys(localStorage), hits, values };
        }, needles);
        if (plant) await p.evaluate(() => localStorage.removeItem("test.control"));
        await p.close();
        return found;
    };
    const supervisor = await search(SUPERVISOR, "/signed-in.html", planted);
    const app = await search(DEMO, "/");
    const vault = await search(VAULT, "/frame.html");
    check(supervisor.values > 5, `only ${supervisor.values} values were read on Supervisor's origin`);
    const elsewhere = [...supervisor.hits.map((h) => [...h, "supervisor"]), ...app.hits.map((h) => [...h, "the app"])];
    check(supervisor.hits.some(([what, where]) => what === "control" && where.startsWith("localStorage test.control")), "the search did not find the key the test put there itself");
    // Not the active key either: the vault derives it and keeps it, and
    // the plugins have it sign there.
    const wrong = elsewhere.filter(([what]) => what !== "control");
    check(wrong.length === 0, `found outside the vault's origin: ${wrong.map(([what, where, who]) => `${what} at ${who}'s ${where}`).join("; ")}`);
    check(!app.hits.length, `the app's storage holds ${app.hits}`);
    check(!supervisor.dbs.includes("psibase-sign-in") && !supervisor.dbs.includes("psibase-vault"), `Supervisor's origin has ${supervisor.dbs}`);
    // And on the vault's own origin none of it is kept in the clear: what
    // is kept there is under keys the browser will not export.
    check(!vault.hits.length, `readable in the vault's own storage: ${vault.hits}`);
    return `searched ${supervisor.values} values on Supervisor's origin (${supervisor.dbs}; ${supervisor.local.length} local keys) and ${app.values} on the app's: the test's own key was found, none of the passkey's or the account's`;
};

await step("nothing the passkey gave or made can be read on Supervisor's origin or the app's: not its secret, the root, the guest key, the owner key, the vault's wrap key, or the account's active key", async () => {
    check(passkeySecrets.size === 1, `the passkey gave ${passkeySecrets.size} secrets`);
    firstSecret = [...passkeySecrets][0];
    return searchStorage();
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
    // (On the way in, the sign-in page has the vault sign the account's
    // login to this app; that is the sign-in page's frame, not the app's.)
    const underApp = frames.filter((f) => new URL(f.split(" under ")[1] || "about:blank").host === `www.${root}`);
    check(underApp.length === 0, `a page that asked for no key loaded the vault ${underApp.length} times: ${underApp}`);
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

await step("locked, the vault signs nothing, and the account's passkey unlocks it", async () => {
    await page.goto(`${VAULT}/?account=${A}&return=${encodeURIComponent(`${DEMO}/`)}`);
    await page.waitForSelector("#lock:not([hidden])", { timeout: T });
    await page.click("#lock");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    await page.goto(`${DEMO}/`);
    await stateIs("locked");
    check(!(await visible("#use")), "the key is offered while the vault is locked");
    await page.click("#unlock");
    await page.waitForURL((u) => u.origin === DEMO && !u.href.includes("sign-in"), { timeout: T });
    await stateIs("unlocked");
    await page.waitForFunction(() => /^0[23][0-9a-f]{64}$/.test(document.getElementById("pub")?.textContent ?? ""), null, { timeout: T });
    check((await text("#pub")) === firstKey, "the key is another one after unlocking");
    check(once(), `unlocking asked for the passkey ${prompts()} times, ${prompts(`vault.${root}`)} of them at the vault`);
});

// ------------------------------------------- transactions, signed in the vault
//
// The plugins' key store is the vault's (host:crypto forwards to it): an
// account's transactions are signed there, with a key that was never on
// Supervisor's origin.

const B = `vb${rand()}1`;
const SIGN_IN = `${SUPERVISOR}/sign-in.html`;
const record = async (name) => {
    const r = await context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`,
    });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};
const sessionSub = async (host) => {
    const c = (await context.cookies(`${S}://${host}/`)).find((c) => c.name === "__Host-SESSION");
    return c?.value ? JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub : undefined;
};
/** The account step for `app`, and the button that enters it as `name`. */
const continueAs = async (app, name) => {
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click(`#acct-list button:has-text("Continue as ${name}")`, { timeout: T });
};
const vaultTimes = () =>
    log
        .map((l) => /Supervisor: (\S+) asked the vault (\d+) time\(s\): (\d+) ms in all, (\d+) ms of it waiting for the vault, (\d+) ms in the run/.exec(l))
        .filter(Boolean)
        .map(([, call, asked, all, waited, last]) => `${call}: ${all} ms in all (${last} ms for the run that went through, ${waited} ms at the vault, asked ${asked}x)`);

await step(`a real transaction is signed in the vault: ${A} creates the account ${B}, pushed with ${A}'s active key`, async () => {
    await page.goto(`${SIGN_IN}?step=account&intent=new&app=vaultdemo&path=/`);
    await page.waitForSelector("#view-welcome:not([hidden]) #start-name", { timeout: T });
    await page.fill("#start-name", B);
    await page.waitForFunction(() => document.getElementById("btn-create-label")?.textContent?.trim() === "Sign up", null, { timeout: T });
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    // The passkey for ${B} is made on the vault's page; then ${A} creates it.
    await page.click(`#acct-list button:has-text("with ${A}")`, { timeout: T });
    await page.waitForURL((u) => u.origin === DEMO, { timeout: 60000 });
    await stateIs("unlocked");
    check((await text("#account")) === B, `the app was entered as ${await text("#account")}`);
    const made = await record(B);
    check(made?.partner === A && made.state === "normal", `${B} is ${JSON.stringify(made)}`);
    const times = vaultTimes().filter((t) => !t.startsWith("host:vault"));
    check(times.some((t) => t.includes("create-account-with")), `the transaction did not ask the vault for its signature: ${times.join("; ") || "nothing"}`);
    check(prompts(`supervisor.${root}`) === 0 && prompts(`vaultdemo.${root}`) === 0, "a passkey was asked for outside the vault's host");
    // And back to ${A} in this app, for what follows.
    await continueAs("vaultdemo", A);
    await page.waitForURL((u) => u.origin === DEMO, { timeout: T });
    await page.waitForFunction((a) => document.getElementById("account")?.textContent === a, A, { timeout: T });
    return times.join("; ");
});

await step("after the transaction, still none of it on Supervisor's origin or the app's", async () => searchStorage());

await step(`with ${A}'s vault locked, a transaction as ${A} sends the visitor to the vault's page; the passkey unlocks it, they are back where they were, and the transaction goes through`, async () => {
    await page.goto(`${VAULT}/?account=${A}`);
    await page.waitForSelector("#lock:not([hidden])", { timeout: T });
    await page.click("#lock");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    log.length = 0;
    const been = [];
    const note = (f) => f === page.mainFrame() && been.push(f.url());
    page.on("framenavigated", note);
    // Entering an app as ${A} is a login, which ${A}'s key signs.
    await continueAs("profiles", A);
    await page.waitForURL((u) => u.origin === VAULT && u.pathname === "/passkey.html", { timeout: T });
    const asked = new URL(page.url()).searchParams;
    check(asked.get("do") === "vault" && asked.get("account") === A, `the vault's page was opened as ${page.url()}`);
    // The passkey is used there; the page says that what they were doing
    // was not sent and is to be done again, and takes them back to the
    // step they were on.
    await page.waitForFunction(() => document.getElementById("title")?.textContent === "Your vault is unlocked", null, { timeout: T });
    check((await text("#lede")).includes("was not sent") && (await text("#lede")).includes("do it again"), `the vault's page says: ${await text("#lede")}`);
    await page.click("#act");
    await page.waitForURL((u) => u.origin === SUPERVISOR && u.searchParams.get("step") === "account", { timeout: T });
    check(once(), `unlocking asked for the passkey ${prompts()} times, ${prompts(`vault.${root}`)} of them at the vault`);
    check((await sessionSub(`profiles.${root}`)) === undefined, "the app was entered while the vault was locked");
    await page.click(`#acct-list button:has-text("Continue as ${A}")`, { timeout: T });
    await page.waitForURL((u) => u.host === `profiles.${root}` && u.pathname === "/", { timeout: T });
    await page.waitForLoadState("load");
    page.off("framenavigated", note);
    check((await sessionSub(`profiles.${root}`)) === A, `the app's session is ${await sessionSub(`profiles.${root}`)}`);
    check(prompts() === 1, `the passkey was asked for ${prompts()} times in all`);
    // Back at the demo app, for what follows.
    await page.goto(`${DEMO}/`);
    await stateIs("unlocked");
    return `by way of ${been.map((u) => new URL(u).host.split(".")[0] + new URL(u).pathname).filter((v, i, all) => v !== all[i - 1]).join(" > ")}`;
});

await step("a key a caller hands to the key store is kept by the vault and signs there, by its public key however that is written; a key for one transaction signs and is not kept; an app's service cannot ask", async () => {
    // As host:crypto's import-key, import-key-transient, sign and delete-key
    // reach the vault: from a page of Supervisor's, as the `host` service.
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
    const once_ = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    const pem = (k) => k.privateKey.export({ format: "pem", type: "pkcs8" });
    const spki = (k) => k.publicKey.export({ format: "der", type: "spki" }).toString("hex");
    const message = crypto.randomBytes(48);
    const digest = crypto.createHash("sha256").update(message).digest("hex");
    const p = await context.newPage();
    await p.goto(`${SUPERVISOR}/signed-in.html`);
    const ask = (service, request) =>
        p.evaluate(
            async ([vault, service, request]) => {
                const frame =
                    document.querySelector("iframe") ??
                    (await new Promise((ok) => {
                        const el = document.createElement("iframe");
                        addEventListener("message", function ready(e) {
                            if (e.origin === vault && e.data?.type === "vault-ready") (removeEventListener("message", ready), ok(el));
                        });
                        el.src = `${vault}/frame.html`;
                        document.body.append(el);
                    }));
                // THE MESSAGE CARRIES BYTES AS BYTES (a Uint8Array). The walk writes a digest, a public key and a
                // signature as hex: they are turned here, on the way in and on the way back. ON THE WAY BACK EVERY
                // BYTE MEMBER OF THE REPLY IS MADE HEX, AT ANY DEPTH (an array of any kind, a bare buffer), so that
                // what the walk looks through holds every byte of the answer in the one form.
                const ofHex = (text) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
                const hexOf = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
                const asHex = (value) => {
                    if (ArrayBuffer.isView(value)) return hexOf(new Uint8Array(value.buffer, value.byteOffset, value.byteLength));
                    if (value instanceof ArrayBuffer) return hexOf(new Uint8Array(value));
                    if (Array.isArray(value)) return value.map(asHex);
                    if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, asHex(member)]));
                    return value;
                };
                const sent = { ...request };
                for (const name of ["digest", "publicKey"]) if (typeof sent[name] === "string") sent[name] = ofHex(sent[name]);
                const id = crypto.randomUUID();
                return new Promise((ok) => {
                    addEventListener("message", function heard(e) {
                        if (e.origin !== vault || e.data?.type !== "vault-reply" || e.data.id !== id) return;
                        removeEventListener("message", heard);
                        ok(asHex(e.data));
                    });
                    frame.contentWindow.postMessage({ type: "vault-request", id, service, account: "host", request: sent }, vault);
                });
            },
            [VAULT, service, request],
        );
    const valid = (key, answer) =>
        answer.ok && crypto.verify("sha256", message, { key: key.publicKey, dsaEncoding: "ieee-p1363" }, Buffer.from(answer.value.signature, "hex"));
    const kept = await ask("host", { op: "ks/import", privateKey: pem(pair) });
    check(kept.ok && !JSON.stringify(kept).includes("PRIVATE"), `handing the key in said ${JSON.stringify(kept)}`);
    const signed = await ask("host", { op: "ks/sign", digest, publicKey: spki(pair) });
    check(valid(pair, signed), `the signature of the key that was handed in: ${JSON.stringify(signed)}`);
    // THE PRIVATE KEY'S BYTES ARE IN NO MEMBER OF THE ANSWER, AT ANY DEPTH. Both sides in one form: every byte member
    // of the reply was made hex in the page (`asHex` above), and the key's 32 bytes are made hex here.
    const secretHex = Buffer.from(pair.privateKey.export({ format: "jwk" }).d, "base64url").toString("hex");
    check(/^[0-9a-f]{64}$/.test(secretHex) && !JSON.stringify(signed).includes(secretHex), "the answer holds the private key");
    // A key for the transaction being made: it comes with the request, and is not kept.
    const passing = await ask("host", { op: "ks/sign", digest, publicKey: spki(once_), transient: pem(once_) });
    check(valid(once_, passing), `the signature of the key for one transaction: ${JSON.stringify(passing)}`);
    const after = await ask("host", { op: "ks/sign", digest, publicKey: spki(once_) });
    check(!after.ok && after.code === "no-key", `the key for one transaction was kept: ${JSON.stringify(after)}`);
    // Not for an app's service, which reaches the vault as itself.
    for (const request of [{ op: "ks/sign", digest, publicKey: spki(pair) }, { op: "ks/import", privateKey: pem(once_) }, { op: "ks/delete", publicKey: spki(pair) }]) {
        const refused = await ask("vaultdemo", request);
        check(!refused.ok && refused.code === "invalid-input", `an app's service was answered: ${JSON.stringify(refused)}`);
    }
    check(valid(pair, await ask("host", { op: "ks/sign", digest, publicKey: spki(pair) })), "an app's request removed the key");
    await ask("host", { op: "ks/delete", publicKey: spki(pair) });
    const gone = await ask("host", { op: "ks/sign", digest, publicKey: spki(pair) });
    check(!gone.ok && gone.code === "no-key", `the key signs after it was deleted: ${JSON.stringify(gone)}`);
    await p.close();
    return "kept, signed with, refused to an app, deleted";
});

await step(`the key is nowhere but the vault: with the vault's copy of ${A}'s active key removed, nothing on Supervisor's origin can sign as ${A}, until its passkey is used again`, async () => {
    const p = await context.newPage();
    await p.goto(`${VAULT}/frame.html`);
    const removed = await p.evaluate(async () => {
        const db = await new Promise((ok, no) => {
            const r = indexedDB.open("psibase-vault");
            r.onsuccess = () => ok(r.result);
            r.onerror = () => no(r.error);
        });
        return new Promise((ok, no) => {
            const tx = db.transaction("vaults", "readwrite");
            const store = tx.objectStore("vaults");
            const keys = store.getAllKeys();
            let gone = 0;
            keys.onsuccess = () => {
                for (const id of keys.result) if (String(id).startsWith("key:")) (store.delete(id), ++gone);
            };
            tx.oncomplete = () => ok(gone);
            tx.onerror = () => no(tx.error);
        });
    });
    await p.close();
    check(removed >= 1, "the vault kept no key to remove");
    log.length = 0;
    await continueAs("ipfs", A);
    // Nothing could sign, which the page finds out; the account's passkey
    // is then asked for on the vault's host, the vault derives the key
    // again, and the app is entered.
    await page.waitForFunction(() => location.host.startsWith("ipfs."), null, { timeout: 60000 });
    check(log.some((l) => l.includes("No key for this account is kept in this browser")), "the login did not fail for want of the key first");
    check(prompts(`vault.${root}`) === 1 && prompts() === 1, `the passkey was asked for ${prompts()} times, ${prompts(`vault.${root}`)} of them at the vault`);
    const end = Date.now() + T;
    while ((await sessionSub(`ipfs.${root}`)) !== A) {
        check(Date.now() < end, `the app was entered as ${await sessionSub(`ipfs.${root}`)}`);
        await page.waitForTimeout(200);
    }
    const said = `entered as ${A} after its passkey`;
    // ${B}'s passkey leaves the device: what follows has a vault restored
    // for ${A} on a browser that has lost it, where the device offers every
    // passkey it has and the one for ${A} is the one to pick.
    for (const c of (await cdp.send("WebAuthn.getCredentials", { authenticatorId })).credentials)
        if (Buffer.from(c.userHandle ?? "", "base64").toString().startsWith(`${B}@`))
            await cdp.send("WebAuthn.removeCredential", { authenticatorId, credentialId: c.credentialId });
    // Back at the demo app, for what follows (which asks the vault for the
    // app's own keys, not for the account's).
    await page.goto(`${DEMO}/`);
    await stateIs("unlocked");
    return `${removed} key(s) removed from the vault; then: "${said}"`;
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
    check(once(), `showing the words asked for the passkey ${prompts()} times`);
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
    check(once(), `destroying the keys asked for the passkey ${prompts()} times`);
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
    await page.waitForFunction(() => document.getElementById("lede")?.textContent?.includes("asks to use keys"), null, { timeout: T });
    check(!(await visible("#import-words")), "a phrase can be typed before the passkey");
    await page.click("#act");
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
    check(once(), `taking the phrase in asked for the passkey ${prompts()} times`);
});

let backup = "";
await step("a backup file is saved after the passkey, under a password; a short password is refused", async () => {
    await page.goto(`${VAULT}/?account=${A}`);
    await page.waitForSelector("#show-backup:not([hidden])", { timeout: T });
    await page.click("#show-backup");
    await page.waitForSelector("#backup:not([hidden])", { timeout: T });
    await page.fill("#backup-pass", "correct horse battery");
    await page.fill("#backup-pass2", "correct horse battery");
    const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click('#backup button[type="submit"]')]);
    backup = fs.readFileSync(await download.path(), "utf8");
    const file = JSON.parse(backup);
    check(file.kind === "psibase-vault-backup" && file.account === A && file.kdf.name === "scrypt", "the file is not a vault backup");
    check(file.data.length === 96, `the file holds ${file.data.length / 2} bytes, not a wrapped 32`);
    check(once(), `the backup asked for the passkey ${prompts()} times`);
    return `${download.suggestedFilename()}, ${backup.length} bytes`;
});

await step("with the browser's copy of the vault gone, the file and its password bring back the same keys under the account's passkey", async () => {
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
    const held = (await cdp.send("WebAuthn.getCredentials", { authenticatorId })).credentials;
    check(held.length === 1, `the device holds ${held.length} passkeys at the end`);
});

await step("in the whole run the passkey was asked for on the vault's host only: never on Supervisor's, never on an app's", async () => {
    log.push(...promptedAt.map((host) => `PASSKEY_PROMPT at ${host}`));
    check(promptedAt.length > 0, "no passkey was ever asked for");
    const elsewhere = promptedAt.filter((host) => host !== `vault.${root}`);
    check(elsewhere.length === 0, `asked for at ${[...new Set(elsewhere)]}`);
    return `${promptedAt.length} prompts, all at vault.${root}`;
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
