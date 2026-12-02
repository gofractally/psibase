// The account flow end to end: sign up, log out, log in, another account,
// switch, and the same with a passkey that gives no secret (a password).
// In Chromium with virtual passkeys, against a running node whose sign-up
// service uses either the development provider or a stand-in provider with
// a page (#login, #approve), such as demo/local-node/oauth-stub.py.
//
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem APP=chainmail \
//   node sign-in-flow.mjs <port> [nameA] [nameB] [nameC]
//
// The rules it holds the page to:
//   - an account has a passkey of its own, named after it, which says which
//     account and chain it is for;
//   - a new account is always made the same way, signed in or not: a name,
//     its passkey, (its password, for a passkey that gives no secret), the
//     provider or one of the visitor's accounts, in;
//   - signing in is a name and one passkey prompt, with no account chooser
//     and no password field for a passkey that needs none;
//   - a passkey picked for the wrong name is named, and nothing is signed in;
//   - the only test of a passkey is the chain: when the chain cannot be asked,
//     nobody is signed in, whatever this browser remembers;
//   - a passkey is one name's for good: if the name is taken while its owner
//     is being verified, they start again, and no other name is created
//     from that passkey;
//   - a passkey is thrown away only when the chain says it opens nothing: a
//     name that is "taken" may be the visitor's own account, made from a
//     page that was cut off, and then the passkey signs them in to it;
//   - a passkey that was made for a name and does not open the account of
//     that name is said to be that, and removed, so that two passkeys with
//     one label can be told apart;
//   - after signing out the browser knows nothing of who was here.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { chromium } from "playwright-core";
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
const A = process.argv[3] ?? `fa${rand()}1`;
const B = process.argv[4] ?? `fb${rand()}1`;
const C = process.argv[5] ?? `fc${rand()}1`;
// The app the visitor is on their way to, and the network's wallet (which
// is entered as whoever is signed in, without asking).
const app = process.env.APP ?? "exchange";
const wallet = process.env.WALLET ?? "tokens2";
const root = `psibase.localhost:${port}`;
const SIGN_IN = `${S}://supervisor.${root}/sign-in.html`;
const shots = process.env.SHOTS ?? "/tmp/sign-in-flow-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });

/** One visitor: a browser profile, one page, and the passkeys of one device. */
const person = async (label, hasPrf) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
    await context.addInitScript(() => {
        if (!navigator.credentials) return;
        for (const m of ["get", "create"]) {
            const orig = navigator.credentials[m].bind(navigator.credentials);
            navigator.credentials[m] = (o) => {
                if (o && o.publicKey && o.uiMode !== "immediate")
                    console.log(
                        `PASSKEY_PROMPT ${m} allow=${o.publicKey.allowCredentials?.length ?? 0}`,
                    );
                return orig(o);
            };
        }
    });
    const page = await context.newPage();
    const log = [];
    const visited = [];
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
    });
    page.on("framenavigated", (f) => f === page.mainFrame() && visited.push(f.url()));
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
            hasPrf,
            hasLargeBlob: true,
            automaticPresenceSimulation: true,
        },
    });
    return { context, page, log, visited, cdp, label, authenticatorId };
};

let n = 0;
const results = [];
const snap = async (p, name) => {
    const file = `${shots}/${String(++n).padStart(2, "0")}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const step = async (p, label, fn) => {
    p.log.length = 0;
    p.visited.length = 0;
    try {
        const out = await fn(p.page);
        results.push(true);
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log("     at " + p.page.url() + "  (" + (await snap(p, "fail")) + ")");
        const text = await p.page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        for (const l of p.log.slice(-25)) console.log("     " + l);
        console.log(`\n${results.length} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

// ------------------------------------------------------------ the chain

const chainId = async (p) =>
    (await (await p.context.request.get(`${S}://supervisor.${root}/common/chainid`)).json()).toLowerCase();
const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`,
    });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};

// ----------------------------------------------------------- the device

/** The passkeys on the visitor's device, with the account each says it is for. */
const passkeys = async (p) =>
    (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.map(
        (c) => ({ ...c, says: Buffer.from(c.userHandle ?? "", "base64").toString() }),
    );
const prompts = (p) => ({
    create: p.log.filter((l) => l.includes("PASSKEY_PROMPT create")).length,
    get: p.log.filter((l) => l.includes("PASSKEY_PROMPT get")).length,
    // How many of the "get" prompts named the passkey wanted.
    narrowed: p.log.filter((l) => /PASSKEY_PROMPT get allow=[1-9]/.test(l)).length,
});
/** What the browser remembers on the supervisor's origin. */
const remembered = (p) =>
    p.page.evaluate(() => ({
        accounts: JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "null"),
        session: !!localStorage.getItem("psibase.guest-session.v1"),
        passkey: localStorage.getItem("psibase.has-passkey.v1"),
    }));
const sessionSub = async (p, host = app) => {
    const c = (await p.context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    if (!c || !c.value) return undefined;
    return JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub;
};

// ------------------------------------------------------------- the page

const T = 30000;
const visible = (page, sel) => page.locator(sel).first().isVisible().catch(() => false);
const welcome = (page) => page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
const buttonSays = (page, text) =>
    page.waitForFunction(
        (want) => document.getElementById("btn-create-label")?.textContent?.trim() === want,
        text,
        { timeout: T },
    );
const notice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** Going to the app without being signed in: wherever the sign-in page puts them. */
const toFirstScreenOrStep = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#signin", { timeout: T });
};
/** The first screen for someone on their way to the app. */
const toFirstScreen = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
};
/**
 * Carries a sign-up or sign-in on from the first screen's button to the
 * app, doing what a visitor would at each screen, each thing once. Returns
 * what it did.
 */
const carryOn = async (p, name, { password, host = `${app}.${root}`, creator } = {}) => {
    const { page } = p;
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${did.join(", ") || "nothing"}`);
        const at = new URL(page.url());
        if (at.host === host && !(await visible(page, "#signin"))) {
            await page.waitForTimeout(400);
            if (new URL(page.url()).host === host) return did;
        }
        if (await visible(page, "#fb-keep:not([hidden]) #fb-kept")) {
            // A passkey that gives no secret: its password, shown once.
            await once("keep-password", async () => {
                p.password = await page.inputValue("#fb-key");
                p.keepForm = {
                    name: await page.inputValue("#fb-keep-name"),
                    readOnly: await page.locator("#fb-keep-name").evaluate((el) => el.readOnly),
                    autocomplete: await page.getAttribute("#fb-key", "autocomplete"),
                };
                await page.click("#fb-kept");
            });
        } else if (await visible(page, "#fb-ask:not([hidden]) #fb-input")) {
            await once("enter-password", async () => {
                p.askForm = { name: await page.inputValue("#fb-name") };
                await page.fill("#fb-input", password ?? p.password ?? "");
                await page.click('#fb-form button[type="submit"]');
            });
        } else if (await visible(page, "#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible(page, "#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", p.handle ?? name);
                await page.click("#approve");
            });
        } else if (creator && (await visible(page, `#acct-list button:has-text("with ${creator}")`))) {
            await once("creator", () => page.click(`#acct-list button:has-text("with ${creator}")`));
        }
        await page.waitForTimeout(300);
    }
};
const signOutEverywhere = async (p) => {
    await p.page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await p.page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    // What the host of client plugins keeps on this device, filed under the account's name
    // (src/host/storage-keys.ts), and the record an earlier form of it kept: put there here,
    // so that every sign-out in this script shows that signing out removes both.
    await p.page.evaluate(() => new Promise((resolve, reject) => {
        localStorage.setItem("psibase.client-host.identity.v1", JSON.stringify({ wallet: { user: "somebody", token: "t" } }));
        const open = indexedDB.open("psibase-client-plugin-tables", 1);
        open.onupgradeneeded = () => open.result.createObjectStore("rows");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
            const db = open.result;
            const tx = db.transaction("rows", "readwrite");
            tx.objectStore("rows").put(new Uint8Array([1]), ["chain", "somebody", "wallet", "watched", "k"]);
            tx.oncomplete = () => { db.close(); resolve(); };
            tx.onerror = () => reject(tx.error);
        };
    }));
    await p.page.click("#btn-forget");
    await welcome(p.page);
    const left = await p.page.evaluate(async () => ({ item: localStorage.getItem("psibase.client-host.identity.v1"), kept: (await indexedDB.databases()).map((d) => d.name) }));
    check(left.item === null, "signing out left the client-plugin host's old record of who was signed in");
    check(!left.kept.includes("psibase-client-plugin-tables"), "signing out left the client plugins' tables: " + left.kept.join(", "));
};

// ====================================================== with a secret (PRF)

const a = await person("A", true);
const chain = await chainId(a);
const says = (name) => `${name}@${chain.slice(0, 32)}`;

await step(a, `${A} signs up: a name, one new passkey, the provider, in`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    check((await page.inputValue("#start-name")) === "", "a name is filled in for a stranger");
    await page.fill("#start-name", A);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    const did = await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 1, `${made.create} passkeys were created`);
    check(made.get <= 1, `the passkey was asked for ${made.get} more times`);
    check(!did.includes("keep-password"), "a password was shown for a passkey that needs none");
    const keys = await passkeys(a);
    check(keys.length === 1, `the device has ${keys.length} passkeys`);
    check(keys[0].says === says(A), `the passkey says "${keys[0].says}", not "${says(A)}"`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, A);
    check(r?.state === "normal", `the account is ${r?.state}`);
    return `prompts: ${JSON.stringify(made)}; did: ${did.join(", ")}; passkey says ${keys[0].says}`;
});

await step(a, "signing out of this browser leaves nothing of who was here", async (page) => {
    await signOutEverywhere(a);
    const left = await remembered(a);
    check(left.accounts === null && !left.session && !left.passkey, `left behind: ${JSON.stringify(left)}`);
    check((await sessionSub(a)) === undefined, `the app still has a session for ${await sessionSub(a)}`);
    check((await page.inputValue("#start-name")) === "", "the name is still filled in");
    return "no accounts, no session, no passkey hint, no cookie";
});

await step(a, `${A} logs in: the name and one passkey prompt, no chooser, no password field`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    const did = await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 0 && made.get === 1, `prompts: ${JSON.stringify(made)}`);
    check(did.length === 0, `the visitor had to: ${did.join(", ")}`);
    check(!a.visited.some((u) => u.includes("step=account")), "the account step was shown");
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `prompts: ${JSON.stringify(made)}`;
});

await step(a, `signed in as ${A}, ${B} is made the same way: a name, a passkey of its own, created by ${A}`, async (page) => {
    await page.goto(`${SIGN_IN}?step=account&intent=new&app=${app}&path=/`);
    await welcome(page);
    check((await page.inputValue("#start-name")) === "", "a name is filled in");
    await page.fill("#start-name", B);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    const did = await carryOn(a, B, { creator: A });
    const made = prompts(a);
    check(made.create === 1, `${made.create} passkeys were created`);
    const keys = await passkeys(a);
    check(keys.length === 2, `the device has ${keys.length} passkeys`);
    check(keys.map((k) => k.says).sort().join() === [says(A), says(B)].sort().join(), `the passkeys say ${keys.map((k) => k.says)}`);
    check((await sessionSub(a)) === B, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, B);
    check(r?.partner === A, `the recovery partner of ${B} is ${r?.partner}`);
    const device = (await remembered(a)).accounts ?? { accounts: [] };
    // (read on the app's page: nothing of the supervisor's is there)
    return `prompts: ${JSON.stringify(made)}; did: ${did.join(", ")}; partner ${r.partner}; ${device.accounts?.length ?? 0} accounts readable from the app's page`;
});

await step(a, `back to ${A} from the account step: no passkey, and the wallet follows`, async (page) => {
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click(`text=Continue as ${A}`);
    await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 0 && made.get === 0, `prompts: ${JSON.stringify(made)}`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    await page.goto(`${S}://${wallet}.${root}/`);
    const did = await carryOn(a, A, { host: `${wallet}.${root}` });
    check(did.length === 0, `opening the wallet, the visitor had to: ${did.join(", ")}`);
    check((await sessionSub(a, wallet)) === A, `the wallet's session is ${await sessionSub(a, wallet)}`);
    return "no prompt; wallet entered as " + A;
});

await step(a, `the session lapses: ${A}'s name is offered and its passkey, and no other, is asked for`, async (page) => {
    // The session ends without a sign-out: the browser still knows the account.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate(() => localStorage.removeItem("psibase.guest-session.v1"));
    await a.context.clearCookies();
    await toFirstScreen(page);
    check((await page.inputValue("#start-name")) === A, `the name offered is "${await page.inputValue("#start-name")}"`);
    await buttonSays(page, "Log in");
    a.log.length = 0;
    await page.click("#btn-create");
    await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 0 && made.get === 1 && made.narrowed === 1, `prompts: ${JSON.stringify(made)}`);
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `prompts: ${JSON.stringify(made)}`;
});

await step(a, `the chain cannot be asked: on a browser that still lists ${A}, another passkey presented for ${A} signs nobody in`, async (page) => {
    // The session ends without a sign-out, so the browser still lists A as
    // an account it holds the signing key of. Someone at this browser
    // names A and presents a passkey that is not A's, at a moment when the
    // account cannot be read from the chain.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate((name) => {
        localStorage.removeItem("psibase.guest-session.v1");
        // Without the note of which passkey opened A, the device offers
        // whatever it has.
        const device = JSON.parse(localStorage.getItem("psibase.accounts.v1"));
        for (const entry of device.accounts) if (entry.name === name) delete entry.credentialId;
        localStorage.setItem("psibase.accounts.v1", JSON.stringify(device));
    }, A);
    await a.context.clearCookies();
    // The device has both passkeys. With A's taken away, the one that can
    // be picked for the name A is B's: the wrong one. (A passkey put back
    // on a virtual device no longer gives its secret, so it stays away.)
    const keys = await passkeys(a);
    check(keys.length === 2, `the device has ${keys.length} passkeys`);
    const ofA = keys.find((k) => k.says === says(A));
    await a.cdp.send("WebAuthn.removeCredential", { authenticatorId: a.authenticatorId, credentialId: ofA.credentialId });
    const listed = ((await remembered(a)).accounts?.accounts ?? []).filter((e) => e.held !== false).map((e) => e.name);
    check(listed.includes(A), `the browser lists ${listed.join(", ") || "nobody"}`);
    // The account's record cannot be read; everything else answers.
    const record = `${S}://auth-sig.${root}/graphql`;
    let refused = 0;
    await page.route(record, (route) => {
        refused++;
        return route.abort();
    });
    await toFirstScreen(page);
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    a.log.length = 0;
    await page.click("#btn-create");
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    await page.unroute(record);
    check(refused > 0, "the account was never asked for");
    check(new URL(page.url()).host === `supervisor.${root}`, `the visitor was sent on to ${page.url()}`);
    check(said.includes("Could not check") && said.includes("nobody was signed in"), `the page said: "${said}"`);
    check((await sessionSub(a)) === undefined, `somebody was signed in: ${await sessionSub(a)}`);
    check(!(await remembered(a)).session, "a session was kept for a passkey that proved nothing");
    const made = prompts(a);
    check(made.create === 0 && made.get === 1, `prompts: ${JSON.stringify(made)}`);
    // With the chain answering, B's passkey opens B, as before.
    await page.fill("#start-name", B);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    await carryOn(a, B);
    check((await sessionSub(a)) === B, `the app's session is ${await sessionSub(a)}`);
    return `"${said}"; the record was refused ${refused} time(s); then ${B} signs in with its own passkey`;
});

await step(a, `on a browser that knows nothing, picking ${B}'s passkey for ${A} is named, and signs nobody in`, async (page) => {
    await signOutEverywhere(a);
    // The device has B's passkey only (the step before took A's away), so
    // the one that can be picked for the name A is the wrong one.
    const keys = await passkeys(a);
    check(keys.length === 1 && keys[0].says === says(B), `the device's passkeys say ${keys.map((k) => k.says)}`);
    await toFirstScreen(page);
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(said.includes(`That is the passkey for ${B}`) && said.includes(A), `the page said: "${said}"`);
    check((await sessionSub(a)) === undefined, `somebody was signed in: ${await sessionSub(a)}`);
    const left = await remembered(a);
    check(!left.session && left.accounts === null, `kept after the wrong passkey: ${JSON.stringify(left)}`);
    const made = prompts(a);
    check(made.create === 0, "a passkey was created");
    return `"${said}"`;
});

// ============================== a sign-up interrupted, and a session left over

const d = await person("D", true);
const D = `fd${rand()}1`;
const D2 = `fe${rand()}1`;

await step(d, `${D} picks a name and stops at the unique-person step: coming back, that step names the account, and another name starts again`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", D);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: T });
    // They leave and come back to the app later.
    await toFirstScreenOrStep(page);
    await page.waitForSelector("#acct-providers button", { timeout: T });
    const title = (await page.locator("#acct-title").innerText()).trim();
    check(title === `Create ${D}`, `the step is titled "${title}"`);
    check((await passkeys(d)).length === 1, `the device has ${(await passkeys(d)).length} passkeys`);
    await page.click("text=Use a different name");
    await welcome(page);
    check((await page.inputValue("#start-name")) === "", `the name field holds "${await page.inputValue("#start-name")}"`);
    const left = await remembered(d);
    check(!left.session && !left.passkey && !left.accounts?.pendingName, `left behind: ${JSON.stringify(left)}`);
    return `"${title}"; then the first screen, with nothing kept`;
});

await step(d, "a session left over with no account and no name starts on the first screen, not at the unique-person step", async (page) => {
    // As an earlier version of the page, or a passkey that turned out not
    // to be an account's, left it: a session, and nothing that says whose.
    await page.fill("#start-name", D2);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: T });
    await page.evaluate(() => {
        localStorage.removeItem("psibase.has-passkey.v1");
        localStorage.removeItem("psibase.accounts.v1");
    });
    d.log.length = 0;
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
    check(!(await visible(page, "#acct-providers button")), "the unique-person step is shown");
    check((await page.inputValue("#start-name")) === "", `the name field holds "${await page.inputValue("#start-name")}"`);
    const made = prompts(d);
    check(made.get === 0 && made.create === 0, `a passkey was asked for: ${JSON.stringify(made)}`);
    check(!(await remembered(d)).session, "the left-over session was kept");
    // And from there it is an ordinary sign-up: one new passkey, named.
    await page.fill("#start-name", D2);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await carryOn(d, D2);
    check(prompts(d).create === 1 && prompts(d).get === 0, `prompts: ${JSON.stringify(prompts(d))}`);
    check((await sessionSub(d)) === D2, `the app's session is ${await sessionSub(d)}`);
    check((await passkeys(d)).some((k) => k.says === says(D2)), "no passkey says it is for the account");
    return `first screen; then ${D2} with ${JSON.stringify(prompts(d))}`;
});

// ================================== the name is taken while its owner is verified

const f = await person("F", true);
const F = `ff${rand()}1`;
const F2 = `fg${rand()}1`;
f.handle = `person-${rand()}`;

await step(f, `${F} is taken while its owner is at the unique-person step: they are sent back to the first screen and told why, and no other name is created from the passkey made for ${F}`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", F);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: T });
    const first = await passkeys(f);
    check(first.length === 1 && first[0].says === says(F), `the device's passkeys say ${first.map((k) => k.says)}`);
    // Meanwhile somebody else, already signed in, creates an account of
    // that name.
    await d.page.goto(`${SIGN_IN}?step=account&intent=new&app=${app}&path=/`);
    await welcome(d.page);
    await d.page.fill("#start-name", F);
    await buttonSays(d.page, "Sign up");
    await d.page.click("#btn-create");
    await carryOn(d, F, { creator: D2 });
    check((await record(d, F))?.partner === D2, `${F} was not created by ${D2}`);
    // The first visitor goes on: verified by the provider, and back.
    f.log.length = 0;
    await page.click("#acct-providers button >> nth=0");
    // (A stand-in provider has a page to approve on; the development
    // provider has none.)
    for (const end = Date.now() + T, done = { approved: false }; !(await visible(page, "#view-welcome:not([hidden])")); ) {
        if (Date.now() > end) throw new Error("did not come back to the first screen");
        if (!done.approved && (await visible(page, "#login"))) {
            done.approved = true;
            await page.fill("#login", f.handle);
            await page.click("#approve");
        }
        await page.waitForTimeout(300);
    }
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(said.includes(`${F} can't be used any more`) && said.includes("taken") && said.includes("choose another name"), `the page said: "${said}"`);
    check(!(await visible(page, "#acct-name-form")), "a form for another name is shown");
    // Said once, and not something an address can make the page say.
    check(![...new URL(page.url()).searchParams.keys()].some((k) => k !== "app" && k !== "path"), `the address carries ${page.url()}`);
    check(!(await page.evaluate(() => sessionStorage.getItem("psibase.sign-in.started-over.v1"))), "the reason is kept, to be said again on a reload");
    const left = await remembered(f);
    check(!left.session && !left.accounts?.pendingName && !left.accounts?.pendingMade, `left behind: ${JSON.stringify(left)}`);
    check(prompts(f).create === 0 && prompts(f).get === 0, `a passkey was asked for: ${JSON.stringify(prompts(f))}`);
    const after = await passkeys(f);
    const removed = !after.some((k) => k.says === says(F));
    // What became of the passkey made for the first name is said too.
    check(said.includes("told to remove") || said.includes("you can delete it"), `the page said: "${said}"`);
    // Another name is another account with a passkey of its own, and the
    // same person is verified again for it.
    f.log.length = 0;
    await page.fill("#start-name", F2);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    const did = await carryOn(f, F2);
    check(prompts(f).create === 1 && prompts(f).get === 0, `prompts: ${JSON.stringify(prompts(f))}`);
    check((await sessionSub(f)) === F2, `the app's session is ${await sessionSub(f)}`);
    const now = await passkeys(f);
    check(now.some((k) => k.says === says(F2)), `no passkey says it is for ${F2}: ${now.map((k) => k.says)}`);
    const owner = await record(f, F);
    check(owner?.partner === D2, `${F} changed hands: its partner is ${owner?.partner}`);
    return `"${said}"; the passkey made for ${F} is ${removed ? "gone from the device" : "still on the device"}; then ${F2}: ${did.join(", ")}, passkeys say ${now.map((k) => k.says).join(", ")}`;
});

// ============================= the visitor's own account, and a page cut off

const g = await person("G", true);
const G = `fh${rand()}1`;
g.handle = `person-${rand()}`;

await step(g, `${G} is created on the chain but the page is cut off before it finishes: coming back, the passkey is asked whose ${G} is, ${G} is signed in, and the passkey is kept`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", G);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: T });
    // From here the page cannot read accounts, so it submits its account
    // and never learns that it landed.
    const records = `${S}://auth-sig.${root}/graphql`;
    await page.route(records, (route) => route.abort());
    await page.click("#acct-providers button >> nth=0");
    for (const end = Date.now() + 60000, done = { approved: false }; ; ) {
        if (Date.now() > end) throw new Error(`${G} was not created`);
        if (!done.approved && (await visible(page, "#login"))) {
            done.approved = true;
            await page.fill("#login", g.handle);
            await page.click("#approve");
        }
        // (Read as somebody who is signed in: a stranger's request for a
        // record is not answered.)
        if (await record(d, G).catch(() => undefined)) break;
        await page.waitForTimeout(300);
    }
    // The tab is closed. The account exists; this browser was not signed
    // in to it and still has the name down as one it is about to create.
    await page.goto("about:blank");
    await page.unroute(records);
    check((await sessionSub(g)) === undefined, `the app's session is ${await sessionSub(g)}`);
    // The sign-up service has not noticed yet that the account landed, so
    // all the page is told is that the name is taken.
    const status = `${S}://x-signup.${root}/status`;
    let asked = 0;
    await page.route(status, async (route) => {
        const response = await route.fetch();
        const body = await response.json();
        if (body.link) body.link.account = null;
        body.accounts = [];
        asked++;
        await route.fulfill({ response, json: body });
    });
    g.log.length = 0;
    await toFirstScreenOrStep(page);
    await carryOn(g, G);
    await page.unroute(status);
    check(asked > 0, "the sign-up service was not asked");
    check((await sessionSub(g)) === G, `the app's session is ${await sessionSub(g)}`);
    const keys = await passkeys(g);
    check(keys.length === 1 && keys[0].says === says(G), `the device's passkeys say ${keys.map((k) => k.says).join(", ") || "nothing"}`);
    const made = prompts(g);
    check(made.create === 0 && made.get === 1 && made.narrowed === 1, `prompts: ${JSON.stringify(made)}`);
    return `signed in as ${G}; its passkey is still on the device; prompts: ${JSON.stringify(made)}`;
});

// ====================== a passkey that does not open the account it was made for

const h = await person("H", true);
const H = `fi${rand()}1`;
h.handle = `person-${rand()}`;

await step(h, `a passkey made for ${H}, which went to somebody else: a browser that cannot remove it is told to delete it; picked for ${H} later, it is said to be what it is and removed`, async (page) => {
    // First on a browser that has no way to tell a password manager to
    // drop a passkey (an older one), while the mark below is set.
    await h.context.addInitScript(() => {
        try {
            if (window.PublicKeyCredential && window.localStorage.getItem("test.no-signal")) {
                Object.defineProperty(window.PublicKeyCredential, "signalUnknownCredential", { value: undefined, configurable: true });
            }
        } catch {
            // A frame with no storage of its own.
        }
    });
    await page.goto(`${S}://supervisor.${root}/common/chainid`);
    await page.evaluate(() => localStorage.setItem("test.no-signal", "1"));
    await toFirstScreen(page);
    await page.fill("#start-name", H);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: T });
    // Somebody else takes the name meanwhile.
    await d.page.goto(`${SIGN_IN}?step=account&intent=new&app=${app}&path=/`);
    await welcome(d.page);
    await d.page.fill("#start-name", H);
    await buttonSays(d.page, "Sign up");
    await d.page.click("#btn-create");
    await carryOn(d, H, { creator: D2 });
    check((await record(d, H))?.partner === D2, `${H} was not created by ${D2}`);
    await page.click("#acct-providers button >> nth=0");
    for (const end = Date.now() + T, done = { approved: false }; !(await visible(page, "#view-welcome:not([hidden])")); ) {
        if (Date.now() > end) throw new Error("did not come back to the first screen");
        if (!done.approved && (await visible(page, "#login"))) {
            done.approved = true;
            await page.fill("#login", h.handle);
            await page.click("#approve");
        }
        await page.waitForTimeout(300);
    }
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const first = await notice(page);
    check(first.includes(`${H} can't be used any more`) && first.includes("you can delete it from your password manager"), `the page said: "${first}"`);
    check((await passkeys(h)).some((k) => k.says === says(H)), "the passkey is gone from a device that was never told to drop it");
    // Later, on a browser that can, the same person tries the name again.
    // The device offers what it has: that passkey.
    await page.evaluate(() => localStorage.removeItem("test.no-signal"));
    await toFirstScreen(page);
    await page.fill("#start-name", H);
    await buttonSays(page, "Log in");
    h.log.length = 0;
    await page.click("#btn-create");
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(said.includes(`That passkey was made for ${H}`) && said.includes("does not open") && said.includes("told to remove it"), `the page said: "${said}"`);
    check(!(await passkeys(h)).some((k) => k.says === says(H)), "the passkey is still on the device");
    check((await sessionSub(h)) === undefined, `somebody was signed in: ${await sessionSub(h)}`);
    const left = await remembered(h);
    check(!left.session && !left.passkey, `left behind: ${JSON.stringify(left)}`);
    check(prompts(h).create === 0 && prompts(h).get === 1, `prompts: ${JSON.stringify(prompts(h))}`);
    check((await record(d, H))?.partner === D2, `${H} changed hands`);
    return `first: "${first}"; then: "${said}"`;
});

// =================================== a passkey that gives no secret (no PRF)

const c = await person("C", false);

await step(c, `${C} signs up with a passkey that gives no secret: its password is shown once, in a form a password manager saves`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    await page.fill("#start-name", C);
    await buttonSays(page, "Sign up");
    await page.click("#btn-create");
    const did = await carryOn(c, C);
    check(did.includes("keep-password"), `no password was shown; did: ${did.join(", ")}`);
    check(did.filter((d) => d === "keep-password").length === 1, "the password was shown more than once");
    check(c.keepForm.name === C && c.keepForm.readOnly, `the form's name field: ${JSON.stringify(c.keepForm)}`);
    check(c.keepForm.autocomplete === "new-password", `the password field is marked ${c.keepForm.autocomplete}`);
    check((c.password ?? "").length >= 40, `the password is "${c.password}"`);
    const keys = await passkeys(c);
    check(keys.length === 1 && keys[0].says === says(C), `the passkeys say ${keys.map((k) => k.says)}`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    return `did: ${did.join(", ")}; prompts: ${JSON.stringify(prompts(c))}`;
});

await step(c, `${C} logs in after signing out: the passkey, then its password on a screen of its own`, async (page) => {
    await signOutEverywhere(c);
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    const did = await carryOn(c, C);
    check(did.join() === "enter-password", `the visitor had to: ${did.join(", ") || "nothing"}`);
    check(c.askForm.name === C, `the password screen named "${c.askForm.name}"`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    return `prompts: ${JSON.stringify(prompts(c))}`;
});

await step(c, `a mistyped password for ${C} is said to be wrong in plain words, where it can be put right; the right one then signs in`, async (page) => {
    await signOutEverywhere(c);
    await toFirstScreen(page);
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    // One character lost in a copy.
    await page.fill("#fb-input", c.password.slice(0, -1));
    await page.click('#fb-form button[type="submit"]');
    await page.waitForFunction(() => document.getElementById("fb-lede")?.classList.contains("si-bad"), null, { timeout: T });
    const said = (await page.locator("#fb-lede").innerText()).trim();
    check(said.includes(`not the password this site made for ${C}`), `the page said: "${said}"`);
    check(!/WIF|check digits|private key/i.test(said), `the page said: "${said}"`);
    check(await visible(page, "#fb-ask:not([hidden]) #fb-input"), "the password screen went away");
    check((await sessionSub(c)) === undefined, `somebody was signed in: ${await sessionSub(c)}`);
    // Put right on the same screen: no second passkey prompt.
    c.log.length = 0;
    await page.fill("#fb-input", c.password);
    await page.click('#fb-form button[type="submit"]');
    await carryOn(c, C);
    check(prompts(c).get === 0, `the passkey was asked for again: ${JSON.stringify(prompts(c))}`);
    check((await sessionSub(c)) === C, `the app's session is ${await sessionSub(c)}`);
    return `"${said.slice(0, 90)}…"; then in with no further passkey prompt`;
});

await step(c, `a well-formed password that is not ${C}'s opens nothing, and the page says the password is wrong`, async (page) => {
    await signOutEverywhere(c);
    await toFirstScreen(page);
    await page.fill("#start-name", C);
    await buttonSays(page, "Log in");
    await page.click("#btn-create");
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    // Another account's password: well formed, and not this passkey's.
    await page.fill("#fb-input", process.env.OTHER_PASSWORD ?? "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn");
    await page.click('#fb-form button[type="submit"]');
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(/password/i.test(said) && said.includes(C), `the page said: "${said}"`);
    check(!/WIF|check digits|private key/i.test(said), `the page said: "${said}"`);
    check((await sessionSub(c)) === undefined, `somebody was signed in: ${await sessionSub(c)}`);
    return `"${said}"`;
});

console.log(`\n${results.length} passed, 0 failed`);
console.log(`accounts: ${A}, ${B}, ${C}; screenshots in ${shots}`);
await browser.close();
