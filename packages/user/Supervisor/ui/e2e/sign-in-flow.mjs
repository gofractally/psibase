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
//   - a first account is signed up for with a sign-in provider: the
//     provider, then the username (the provider's handle is proposed and
//     can be changed), then its passkey (and its password, for a passkey
//     that gives no secret), in. Until there is a passkey the sign-up has
//     a session of its own, of which nothing is left afterwards;
//   - the first screen logs in: a name that is not an account is said to
//     be none, and is not turned into a sign-up;
//   - a further account is made as a first one is, through the sign-in
//     provider, from the accounts' own button, and gets a passkey of its
//     own; the sign-in page makes no account from one the visitor has
//     (a new account has to be funded, which an app with the wallet does);
//   - a passkey is only ever asked for on the vault's host;
//   - signing in is a name and one passkey prompt, with no account chooser
//     and no password field for a passkey that needs none;
//   - a passkey picked for the wrong name is named, and nothing is signed in;
//   - the only test of a passkey is the chain: when the chain cannot be asked,
//     nobody is signed in, whatever this browser remembers;
//   - a passkey is made last, for a name that is free at that moment: a
//     name taken while its owner was choosing costs no passkey, and one
//     taken in the instant after is said to be, with what became of the
//     passkey made for it;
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
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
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

/** Every host a passkey was asked for on, by anyone, in the whole run. */
const promptedAt = [];
const people = [];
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
                        `PASSKEY_PROMPT ${m} allow=${o.publicKey.allowCredentials?.length ?? 0} at=${location.host}`,
                    );
                return orig(o);
            };
        }
    });
    const page = await context.newPage();
    const log = [];
    const visited = [];
    page.on("console", (m) => {
        const at = /^PASSKEY_PROMPT .* at=(\S+)/.exec(m.text());
        if (at) promptedAt.push(at[1]);
        log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`);
    });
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
    const one = { context, page, log, visited, cdp, label, authenticatorId };
    people.push(one);
    return one;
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
const carryOn = async (p, name, { password, host = `${app}.${root}` } = {}) => {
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
        // (The app's host also serves the entering page, which a visitor passes on the way in and shows "Finishing
        // sign-in" while the vault's and the supervisor's frames collect: that is not the app yet. signin-lib.mjs.)
        if (at.host === host && !at.pathname.startsWith("/common/enter") && !(await visible(page, "#signin"))) {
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
        } else if (await visible(page, "#providers button")) {
            // The sign-up service's own first page: the ways it offers (gofractally/psibase#2390).
            await once("how", async () => {
                await page.click("#providers button >> nth=0");
            });
        } else if (await visible(page, "#form:not([hidden]) #create")) {
            // Back from the provider: the username, proposed from the
            // provider's handle, and the button that makes its passkey.
            await once("name", async () => {
                p.nameForm = { proposed: await page.inputValue("#name") };
                if (p.nameForm.proposed !== name) await page.fill("#name", name);
                await page.waitForSelector("#create:not([disabled])", { timeout: T });
                p.nameForm.button = (await page.locator("#create").innerText()).trim();
                await page.click("#create");
            });
        } else if (await visible(page, "#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", p.handle ?? name);
                await page.click("#approve");
            });
        }
        await page.waitForTimeout(300);
    }
};
/** "New here?": the first screen's button for the sign-in provider. */
const PROVIDER = "#start-new:not([hidden]) #start-providers button >> nth=0";
/** Signs up from the first screen: the provider, the username, its passkey, in. */
const signUp = async (p, name, options) => {
    await p.page.click(PROVIDER);
    return carryOn(p, name, options);
};
/** From the first screen through the provider to the screen that asks for the username. */
const toNameScreen = async (p, handle) => {
    await p.page.click(PROVIDER);
    await p.page.waitForSelector("#providers button", { timeout: T });
    await p.page.click("#providers button >> nth=0");
    await p.page.waitForSelector("#login", { timeout: T });
    await p.page.fill("#login", handle);
    await p.page.click("#approve");
    await p.page.waitForSelector("#form:not([hidden]) #name", { timeout: T });
};
const nameHint = async (page) => ((await page.locator("#hint").innerText().catch(() => "")) ?? "").trim();
const acctNotice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** What a sign-up keeps for itself while it has no passkey (signup.ts): for this tab, on the supervisor's origin. */
const signUpKept = (p) => p.page.evaluate(() => sessionStorage.getItem("psibase.sign-up.v1"));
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

await step(a, `${A} signs up: the provider first, then the username it proposes, then one new passkey, in; nothing is left of the sign-up's own session`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    check((await page.inputValue("#start-name")) === "", "a name is filled in for a stranger");
    await buttonSays(page, "Log in");
    await page.waitForSelector(PROVIDER, { timeout: T });
    const offered = (await page.locator("#start-providers button").allInnerTexts()).map((t) => t.trim());
    check(offered.length >= 1 && offered.every((t) => t.length > 0), `the providers offered: ${JSON.stringify(offered)}`);
    await snap(a, "first-screen");
    // The provider is asked before any passkey exists.
    await page.click(PROVIDER);
    // The sign-up service's own first page, on its own host: no passkey yet.
    await page.waitForSelector("#providers button", { timeout: T });
    check(new URL(page.url()).host === `x-signup.${root}`, `the ways to sign up are shown at ${page.url()}`);
    check(prompts(a).create === 0 && prompts(a).get === 0, `a passkey was asked for before the provider: ${JSON.stringify(prompts(a))}`);
    check((await passkeys(a)).length === 0, "a passkey exists before the provider was asked");
    const did = await carryOn(a, A);
    check(did.join() === "how,provider-page,name", `the visitor had to: ${did.join(", ")}`);
    // The handle given to the provider is the name proposed, and the
    // button says what it will create.
    check(a.nameForm.proposed === A, `the name proposed was "${a.nameForm.proposed}"`);
    check(a.nameForm.button === `Create ${A}`, `the button said "${a.nameForm.button}"`);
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
    // The session the sign-up made for itself is gone; the browser's
    // session is the passkey's.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    check((await signUpKept(a)) === null, `the sign-up's own session is still kept: ${await signUpKept(a)}`);
    const left = await remembered(a);
    check(left.session && left.passkey, `after signing up the browser has ${JSON.stringify(left)}`);
    return `prompts: ${JSON.stringify(made)}; did: ${did.join(", ")}; proposed "${a.nameForm.proposed}"; passkey says ${keys[0].says}`;
});

await step(a, "signing out of this browser leaves nothing of who was here", async (page) => {
    await signOutEverywhere(a);
    const left = await remembered(a);
    check(left.accounts === null && !left.session && !left.passkey, `left behind: ${JSON.stringify(left)}`);
    check((await sessionSub(a)) === undefined, `the app still has a session for ${await sessionSub(a)}`);
    check((await page.inputValue("#start-name")) === "", "the name is still filled in");
    check((await signUpKept(a)) === null, "a sign-up's session is kept");
    return "no accounts, no session, no passkey hint, no cookie, no sign-up session";
});

await step(a, `${A} logs in: the name and one passkey prompt, no chooser, no password field`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    await page.fill("#start-name", A);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    const did = await carryOn(a, A);
    const made = prompts(a);
    check(made.create === 0 && made.get === 1, `prompts: ${JSON.stringify(made)}`);
    check(did.length === 0, `the visitor had to: ${did.join(", ")}`);
    check(!a.visited.some((u) => u.includes("step=account")), "the account step was shown");
    check((await sessionSub(a)) === A, `the app's session is ${await sessionSub(a)}`);
    return `prompts: ${JSON.stringify(made)}`;
});

/**
 * Somebody who is signed in makes a further account: through the sign-in provider, from the
 * accounts' own button, as another of the provider's identities (it gives each one account).
 */
const anotherThroughProvider = async (p, name) => {
    await p.page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await p.page.click('#acct-list button[data-signup="provider"]', { timeout: T });
    const as = { ...p, handle: `person-${name}` };
    const did = await carryOn(as, name);
    p.nameForm = as.nameForm;
    return did;
};

await step(a, `signed in as ${A}, ${B} is made through the provider from the accounts' own button, with a passkey of its own; the sign-in page offers no way to create an account from ${A}`, async (page) => {
    // The address that led to "which of your accounts creates it" is the accounts now, and they do not offer it.
    await page.goto(`${SIGN_IN}?step=account&intent=new&app=${app}&path=/`);
    await page.waitForSelector(`#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`, { timeout: T });
    await page.waitForSelector('#acct-list button[data-signup="provider"]', { timeout: T });
    const offered = await page.locator("#acct-list button").allInnerTexts();
    check(!offered.some((t) => /Create another account|from one of yours|Create with/.test(t)), `the accounts offer: ${offered.join(" | ")}`);
    check(!(await visible(page, "#view-welcome:not([hidden])")), "the first screen is shown to name a further account");
    const did = await anotherThroughProvider(a, B);
    const made = prompts(a);
    check(made.create === 1, `${made.create} passkeys were created`);
    const keys = await passkeys(a);
    check(keys.length === 2, `the device has ${keys.length} passkeys`);
    check(keys.map((k) => k.says).sort().join() === [says(A), says(B)].sort().join(), `the passkeys say ${keys.map((k) => k.says)}`);
    check((await sessionSub(a)) === B, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, B);
    check(!!r && r.partner !== A, `${B} has ${A} for its recovery partner: it was created by ${A}`);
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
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

await step(d, `a name that is not an account greys out Log in: ${D} is said to be no account, and no passkey is made`, async (page) => {
    await toFirstScreen(page);
    await page.fill("#start-name", D);
    // For a stranger the button only ever logs in, whatever is typed.
    await page.waitForTimeout(900);
    await buttonSays(page, "Log in");
    // The button is greyed out for a name that is not an account, and the
    // page says so without being asked; pressing Enter does nothing.
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    check(await page.locator("#btn-create").isDisabled(), "Log in can be pressed for a name that is not an account");
    await page.press("#start-name", "Enter");
    await page.waitForTimeout(600);
    const said = await notice(page);
    check(said.includes(`There is no account called ${D}`) && said.includes("New here?"), `the page said: "${said}"`);
    // An empty field: greyed out too. An account's name: usable.
    await page.fill("#start-name", "");
    await page.waitForTimeout(600);
    check(await page.locator("#btn-create").isDisabled(), "Log in can be pressed with no name");
    check(await visible(page, "#view-welcome:not([hidden])"), "the first screen was left");
    check(await visible(page, PROVIDER), "the provider's button is not offered");
    check(!d.visited.some((u) => u.includes("step=account") || u.includes("passkey.html")), `the visitor was sent on: ${d.visited.join(" > ")}`);
    check(prompts(d).create === 0 && prompts(d).get === 0, `a passkey was asked for: ${JSON.stringify(prompts(d))}`);
    check((await passkeys(d)).length === 0, "a passkey was made");
    const left = await remembered(d);
    check(!left.session && !left.passkey && left.accounts === null, `left behind: ${JSON.stringify(left)}`);
    check((await signUpKept(d)) === null, "a sign-up was started");
    return `"${said}"`;
});

await step(d, "a provider handle too short for a username is shown as it is, with the rule, on the sign-up service's own page; leaving it keeps nothing in this browser and makes no passkey", async (page) => {
    const short = `d${rand().slice(0, 3)}`;
    await toNameScreen(d, short);
    check((await page.inputValue("#name")) === short, `the name proposed is "${await page.inputValue("#name")}", not "${short}"`);
    await page.waitForFunction(() => (document.getElementById("hint")?.textContent ?? "").includes("8 to 10"), null, { timeout: T });
    const rule = await nameHint(page);
    check(rule.includes("8 to 10 characters") && rule.includes("4 more needed"), `the rule is said as: "${rule}"`);
    check(await page.locator("#create").isDisabled(), "a name that is too short can be created");
    const lede = (await page.locator("#lede").innerText()).trim();
    check(lede.includes(`verified as ${short}`), `the screen says: "${lede}"`);
    await snap(d, "name-screen-short");
    // They leave and come back to the app later. A sign-up is the sign-up service's own, under its ticket: nothing of
    // it is kept in this browser, so the app asks who they are from the start, and no passkey was made.
    await toFirstScreenOrStep(page);
    await welcome(page);
    check(prompts(d).create === 0 && prompts(d).get === 0 && (await passkeys(d)).length === 0, "a passkey was made before a name was chosen");
    check((await page.inputValue("#start-name")) === "", `the name field holds "${await page.inputValue("#start-name")}"`);
    const left = await remembered(d);
    check(!left.session && !left.passkey && !left.accounts?.pendingName, `left behind: ${JSON.stringify(left)}`);
    check((await signUpKept(d)) === null, "a session of the sign-up's own is kept");
    return `"${short}": "${rule}"; then the first screen, with nothing kept`;
});

await step(d, `the name proposed is the provider's handle as a username can be written, and it can be changed: ${D2} is created, with one passkey named for it`, async (page) => {
    d.log.length = 0;
    // A handle as a provider allows them: capitals, and a digit first,
    // which a username cannot have.
    const handle = `9${rand().toUpperCase()}Zq`;
    const proposed = handle.toLowerCase().replace(/[^a-z0-9-]/g, "").replace(/^[^a-z]+/, "");
    await toNameScreen(d, handle);
    check((await page.inputValue("#name")) === proposed, `"${handle}" was proposed as "${await page.inputValue("#name")}", not "${proposed}"`);
    await page.waitForFunction(() => (document.getElementById("hint")?.textContent ?? "").includes("is available"), null, { timeout: T });
    check((await page.locator("#create").innerText()).trim() === `Create ${proposed}`, `the button says "${await page.locator("#create").innerText()}"`);
    await snap(d, "name-screen");
    // They would rather be called something else.
    const did = await carryOn(d, D2);
    check(did.join() === "name", `the visitor had to: ${did.join(", ")}`);
    check(d.nameForm.button === `Create ${D2}`, `the button said "${d.nameForm.button}"`);
    check(prompts(d).create === 1 && prompts(d).get === 0, `prompts: ${JSON.stringify(prompts(d))}`);
    check((await sessionSub(d)) === D2, `the app's session is ${await sessionSub(d)}`);
    const keys = await passkeys(d);
    check(keys.length === 1 && keys[0].says === says(D2), `the device's passkeys say ${keys.map((k) => k.says)}`);
    check(!(await record(d, proposed)) || proposed === D2, `an account was made under the proposed name ${proposed}`);
    return `"${handle}" was proposed as "${proposed}"; created as ${D2}; prompts ${JSON.stringify(prompts(d))}`;
});

await step(d, "a session left over with no account behind it starts on the first screen, and asks for nothing", async (page) => {
    // As an earlier version of the page, or a passkey that turned out not
    // to be an account's, left it: a session, and nothing that says whose.
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate(() => {
        localStorage.removeItem("psibase.has-passkey.v1");
        localStorage.removeItem("psibase.accounts.v1");
    });
    await d.context.clearCookies();
    d.log.length = 0;
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
    check(!(await visible(page, "#form:not([hidden])")), "a step of a sign-up is shown");
    check((await page.inputValue("#start-name")) === "", `the name field holds "${await page.inputValue("#start-name")}"`);
    const made = prompts(d);
    check(made.get === 0 && made.create === 0, `a passkey was asked for: ${JSON.stringify(made)}`);
    check(!(await remembered(d)).session, "the left-over session was kept");
    // And from there it is an ordinary log-in.
    await page.fill("#start-name", D2);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await carryOn(d, D2);
    check(prompts(d).create === 0 && prompts(d).get === 1, `prompts: ${JSON.stringify(prompts(d))}`);
    check((await sessionSub(d)) === D2, `the app's session is ${await sessionSub(d)}`);
    return `first screen; then ${D2} logs in with ${JSON.stringify(prompts(d))}`;
});

// ================================== the name is taken while its owner is verified

const f = await person("F", true);
const F = `ff${rand()}1`;
const F2 = `fg${rand()}1`;
f.handle = `person-${rand()}`;

await step(f, `${F} is taken while its owner is choosing it: "Create ${F}" asks again first, says so, and makes no passkey; another name gets the one passkey`, async (page) => {
    await toFirstScreen(page);
    await toNameScreen(f, f.handle);
    await page.fill("#name", F);
    await page.waitForSelector("#create:not([disabled])", { timeout: T });
    check((await nameHint(page)) === `${F} is available.`, `the screen says: "${await nameHint(page)}"`);
    // Meanwhile somebody else, already signed in, makes an account of
    // that name (through the provider, as every account is made).
    await anotherThroughProvider(d, F);
    const theirs = JSON.stringify(await record(d, F));
    check(theirs !== "null" && theirs !== undefined, `${F} was not made by the other visitor`);
    // The first visitor goes on with the name the screen called available.
    f.log.length = 0;
    await page.click("#create");
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    const said = await acctNotice(page);
    check(said.includes(`${F} can't be used`) && said.includes("taken"), `the page said: "${said}"`);
    check(await visible(page, "#form:not([hidden]) #name"), "the name is not asked for again where it can be changed");
    check(!f.visited.some((u) => u.includes("passkey.html")), "the visitor was sent to the vault for a name that was taken");
    check(prompts(f).create === 0 && prompts(f).get === 0, `a passkey was asked for: ${JSON.stringify(prompts(f))}`);
    check((await passkeys(f)).length === 0, `the device has a passkey for a name that was never ${F}'s: ${(await passkeys(f)).map((k) => k.says)}`);
    // Another name, on the same screen: the same person need not be
    // verified again, and the passkey is made for that name.
    await page.fill("#name", F2);
    const did = await carryOn(f, F2);
    check(did.join() === "name", `the visitor had to: ${did.join(", ")}`);
    check(prompts(f).create === 1 && prompts(f).get === 0, `prompts: ${JSON.stringify(prompts(f))}`);
    check((await sessionSub(f)) === F2, `the app's session is ${await sessionSub(f)}`);
    const now = await passkeys(f);
    check(now.length === 1 && now[0].says === says(F2), `the device's passkeys say ${now.map((k) => k.says)}`);
    const owner = JSON.stringify(await record(f, F));
    check(owner === theirs, `${F} changed hands: its record was ${theirs} and is ${owner}`);
    return `"${said}"; no passkey for ${F}; then ${F2}: ${did.join(", ")}, passkeys say ${now.map((k) => k.says).join(", ")}`;
});

await step(await person("E", true), `a provider sign-in that already has an account is not asked for a username: it is told to log in or recover, no passkey is made, and nothing is kept`, async (page) => {
    const e = people.at(-1);
    await toFirstScreen(page);
    // The same person as ${F2}'s owner, on a browser that knows nothing.
    await page.click(PROVIDER);
    await page.waitForSelector("#providers button", { timeout: T });
    await page.click("#providers button >> nth=0");
    await page.waitForSelector("#login", { timeout: T });
    await page.fill("#login", f.handle);
    await page.click("#approve");
    // The provider sends them back to the sign-up service's first page, which says so.
    await page.waitForFunction(() => /has an account already/.test(document.getElementById("notice")?.textContent ?? ""), null, { timeout: T });
    check(new URL(page.url()).host === `x-signup.${root}` && new URL(page.url()).pathname === "/", `it is said at ${page.url()}`);
    check(!/provider_error/.test(page.url()), `the address keeps the word for it: ${page.url()}`);
    const said = (await page.locator("#notice").innerText()).trim();
    check(said.includes("has an account already") && said.includes("Log in") && said.includes("Recover"), `the page said: "${said}"`);
    // Which account is not said to someone who has shown no passkey.
    check(!said.includes(F2), `the page named the account: "${said}"`);
    check(!(await visible(page, "#form:not([hidden])")), "a username is asked for");
    check((await passkeys(e)).length === 0 && prompts(e).create === 0, "a passkey was made");
    const left = await remembered(e);
    check(!left.session && !left.passkey && left.accounts === null, `left behind: ${JSON.stringify(left)}`);
    check((await signUpKept(e)) === null, "the sign-up's own session is still kept");
    return `"${said}"`;
});

// ============================= the visitor's own account, and a page cut off

const g = await person("G", true);
const G = `fh${rand()}1`;
g.handle = `person-${rand()}`;

await step(g, `${G} is created on the chain but the vault's page is closed before it hears so: coming back, the app asks who this is, the name and the passkey that was made sign ${G} in, and no second passkey is made`, async (page) => {
    await toFirstScreen(page);
    await toNameScreen(g, g.handle);
    await page.fill("#name", G);
    await page.waitForSelector("#create:not([disabled])", { timeout: T });
    // The sign-up service creates the account, and its answer never reaches the vault's page.
    const finalise = `${S}://x-signup.${root}/finalise`;
    await page.route(finalise, async (route) => {
        // (Only the request that gives the keys: before any passkey the vault's page asks where the sign-up stands, and that is let through.)
        if (route.request().method() !== "POST" || !(route.request().postData() ?? "").includes('"owner"')) return route.continue();
        await route.fetch().catch(() => undefined);
        // (Never answered: the page is closed while it waits.)
    });
    await page.click("#create");
    for (const end = Date.now() + 60000; ; ) {
        if (Date.now() > end) throw new Error(`${G} was not created`);
        // (Read as somebody who is signed in: a stranger's request for a record is not answered.)
        if (await record(d, G).catch(() => undefined)) break;
        await page.waitForTimeout(300);
    }
    check(new URL(page.url()).host === `vault.${root}`, `while the account is made the visitor is at ${page.url()}`);
    // The tab is closed. The account exists; nothing was left for the app, and this browser is signed in nowhere.
    await page.goto("about:blank");
    await page.unroute(finalise);
    check((await sessionSub(g)) === undefined, `the app's session is ${await sessionSub(g)}`);
    check((await passkeys(g)).length === 1, `the device has ${(await passkeys(g)).length} passkeys`);
    g.log.length = 0;
    // Coming back: the app asks who this is, from the start. The name, and the passkey made for it.
    await toFirstScreenOrStep(page);
    await welcome(page);
    await page.fill("#start-name", G);
    await buttonSays(page, "Log in");
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await carryOn(g, G);
    check((await sessionSub(g)) === G, `the app's session is ${await sessionSub(g)}`);
    const made = prompts(g);
    check(made.create === 0 && made.get >= 1, `prompts: ${JSON.stringify(made)}`);
    const keys = await passkeys(g);
    check(keys.length === 1 && keys[0].says === says(G), `the device's passkeys say ${keys.map((k) => k.says)}`);
    return `created while the vault's page was closed; then logged in by name with ${JSON.stringify(made)}; one passkey, ${keys[0].says}`;
});

// ====================== a passkey that does not open the account it was made for

const h = await person("H", true);
const H = `fi${rand()}1`;
h.handle = `person-${rand()}`;

/** The record of the account the other visitor made under the name, as it was made. */
let madeH;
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
    // (The mark is read where the passkey is used and its password manager
    // is told things: on the vault's origin, gofractally/psibase#2334.)
    await page.goto(`${S}://vault.${root}/common/chainid`);
    await page.evaluate(() => localStorage.setItem("test.no-signal", "1"));
    await toFirstScreen(page);
    await toNameScreen(h, h.handle);
    await page.fill("#name", H);
    await page.waitForSelector("#create:not([disabled])", { timeout: T });
    // The passkey is made for a name that is free, on the vault's own page. Somebody else takes the name in the
    // instant between that and the account being created: here, while the vault's request to the sign-up service
    // (its finalise address) is held.
    const creation = `${S}://x-signup.${root}/finalise`;
    let held = 0;
    await page.route(creation, async (route) => {
        const body = route.request().method() === "POST" ? (route.request().postData() ?? "") : "";
        if (body.includes('"owner"') && held++ === 0) {
            // (Through the provider, as every account is made.)
            await anotherThroughProvider(d, H);
            madeH = JSON.stringify(await record(d, H));
        }
        await route.continue();
    });
    await page.click("#create");
    // The vault's page says so, in its own words, and what becomes of the passkey it made.
    await page.waitForURL((u) => u.host === `vault.${root}`, { timeout: T });
    await page.waitForSelector('#act:not([hidden]):has-text("Choose another name")', { timeout: 90000 });
    await page.unroute(creation);
    check(held > 0, "the account's creation was never asked for");
    check(!!madeH && madeH !== "null", `${H} was not made by the other visitor`);
    const first = (await page.locator("#lede").innerText()).trim();
    check(first.includes(`${H} was taken`) && first.includes("you can delete it from your password manager"), `the vault's page said: "${first}"`);
    check((await passkeys(h)).some((k) => k.says === says(H)), "the passkey is gone from a device that was never told to drop it");
    check((await sessionSub(h)) === undefined, `somebody was signed in: ${await sessionSub(h)}`);
    // They are asked for another name, on the sign-up service's page again, under the same sign-up; and give up.
    await page.click("#act");
    await page.waitForURL((u) => u.host === `x-signup.${root}` && u.pathname === "/name", { timeout: T });
    await page.waitForSelector("#form:not([hidden]) #name", { timeout: T });
    const second = await acctNotice(page);
    check(second.includes("taken"), `the name page said: "${second}"`);
    check((await page.inputValue("#name")) === "", `the name field still holds "${await page.inputValue("#name")}"`);
    check(!/su_error/.test(page.url()), `the address keeps the word for it: ${page.url()}`);
    await page.click("#leave");
    await welcome(page);
    check((await signUpKept(h)) === null, "a session of the sign-up's own is kept");
    // Later, on a browser that can, the same person tries the name again.
    // The device offers what it has: that passkey.
    await page.goto(`${S}://vault.${root}/common/chainid`);
    await page.evaluate(() => localStorage.removeItem("test.no-signal"));
    await toFirstScreen(page);
    await page.fill("#start-name", H);
    await buttonSays(page, "Log in");
    h.log.length = 0;
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForFunction(() => (document.getElementById("notice")?.textContent ?? "").trim().length > 0, null, { timeout: T });
    const said = await notice(page);
    check(said.includes(`That passkey was made for ${H}`) && said.includes("does not open") && said.includes("told to remove it"), `the page said: "${said}"`);
    check(!(await passkeys(h)).some((k) => k.says === says(H)), "the passkey is still on the device");
    check((await sessionSub(h)) === undefined, `somebody was signed in: ${await sessionSub(h)}`);
    const left = await remembered(h);
    check(!left.session && !left.passkey, `left behind: ${JSON.stringify(left)}`);
    check(prompts(h).create === 0 && prompts(h).get === 1, `prompts: ${JSON.stringify(prompts(h))}`);
    check(JSON.stringify(await record(d, H)) === madeH, `${H} changed hands: its record was ${madeH} and is ${JSON.stringify(await record(d, H))}`);
    return `first: "${first}"; then: "${said}"`;
});

// =================================== a passkey that gives no secret (no PRF)

const c = await person("C", false);

await step(c, `${C} signs up with a passkey that gives no secret: its password is shown once, in a form a password manager saves`, async (page) => {
    await toFirstScreen(page);
    check((await page.locator('#start-form input[type="password"]').count()) === 0, "the first screen has a password field");
    const did = await signUp(c, C);
    check(did.includes("keep-password"), `no password was shown; did: ${did.join(", ")}`);
    check(did.indexOf("name") < did.indexOf("keep-password"), `the password came before the name: ${did.join(", ")}`);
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.waitForSelector("#fb-ask:not([hidden]) #fb-input", { timeout: T });
    // One character lost in a copy.
    await page.fill("#fb-input", c.password.slice(0, -1));
    await page.click('#fb-form button[type="submit"]');
    // (The password is asked for on the vault's page, which says so in its notice.)
    await page.waitForSelector("#notice:not([hidden])", { timeout: T });
    const said = (await page.locator("#notice").innerText()).trim();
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
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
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

await step(a, "in the whole run a passkey was asked for on the vault's host only, and no sign-up left its own session behind", async () => {
    check(promptedAt.length > 0, "no passkey was ever asked for");
    const elsewhere = [...new Set(promptedAt.filter((host) => host !== `vault.${root}`))];
    check(elsewhere.length === 0, `a passkey was asked for at ${elsewhere}`);
    // Each device has one passkey for each account that was made on it
    // and is still its own, and none for a name that never became one.
    for (const [who, names] of [[c, [C]], [d, [D2, F, H]], [f, [F2]], [g, [G]], [h, []]]) {
        const has = (await passkeys(who)).map((k) => k.says).sort();
        const want = names.map(says).sort();
        check(has.join() === want.join(), `${who.label}'s device has passkeys for ${has.join(", ") || "nothing"}, not ${want.join(", ") || "nothing"}`);
    }
    for (const who of people) {
        await who.page.goto(`${S}://supervisor.${root}/common/chainid`);
        const kept = await who.page.evaluate(() => ({
            tab: Object.keys(sessionStorage).filter((k) => k.includes("sign-up")),
            browser: Object.keys(localStorage).filter((k) => k.includes("sign-up")),
        }));
        check(kept.tab.length === 0 && kept.browser.length === 0, `${who.label} still has ${JSON.stringify(kept)}`);
    }
    return `${promptedAt.length} prompts, all at vault.${root}`;
});

console.log(`\n${results.length} passed, 0 failed`);
console.log(`accounts: ${A}, ${B}, ${C}; screenshots in ${shots}`);
await browser.close();
