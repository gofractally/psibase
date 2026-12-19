// SIGNING UP IS ACCEPTING AN INVITE (gofractally/psibase#2532), in a browser.
//
// A chain booted by tools/page-load/boot-chain.sh: sign-up is open with the
// development provider, and the sign-up service invites as `signupsvc`,
// funded from the treasury (tools/signup/open-signup.sh).
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//       node signup-via-invite.mjs <port> <chain-dir> <build-dir>
//
// run from a directory that has playwright-core in node_modules.
// BOOT_KEY: the private key file of the producer's account, on a chain
// booted with a key (boot-chain.sh's BOOT_KEY); a chain booted without a key
// needs none. It signs what is sent as `root` too, as `psibase create` is:
// the producers' authority is proven by the producers' accounts. Such a
// chain has a block-signing key, in <chain-dir>/block.key (or the file
// BOOT_BLOCK_KEY names), which signs blocks and nothing else, and THE FIRST
// STEP on such a chain is that nothing of the producers' is taken unsigned
// or with the block key's signature alone, and that it is taken with the
// producer's account's. On a chain booted without a key the first step is
// that the producer's account, on auth-any, takes it unsigned.
//
// PART 1, the node's own sign-up: "Create an account" on the sign-up
// service's first page; the development provider; the page that asks for
// the invite; the invite's own page, from the operator's inviting account;
// a name; a passkey in the vault's window; Home, signed in. Then what the
// chain says: the account's recovery partner is the inviting account, the
// gift is what the operator set, and the sign-up service counted one invite.
//
// PART 2, somebody's own invite, and who is told it was used: an account
// made by the command line (`carol`, on auth-sig with a key made for this
// run, which signs what is pushed as her) makes a gift invite; a second visitor
// accepts it in the browser; the new account's recovery partner is carol;
// carol's session reads `consumed` and is told which account her invite
// made; another account's session, a visitor with no session, and the new
// account's own page in Home are refused.
import { chromium } from "playwright-core";
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
// (Run from a copy elsewhere, as a script that needs node_modules beside it is: CHAIN_CLI names the file.)
const { producersSign, producersOpen } = await import(process.env.CHAIN_CLI ?? new URL("../../../user/Tokens/ui/e2e/chain-cli.mjs", import.meta.url).href);

const [port, chainDir, buildDir] = process.argv.slice(2);
if (!/^\d+$/.test(port ?? "") || !chainDir || !buildDir) {
    console.error("usage: signup-via-invite.mjs <port> <chain-dir> <build-dir>   (PSIBASE_HOST names the network)");
    process.exit(2);
}
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
const root = `${host}:${port}`;
const S = "https";
const INVITER = process.env.INVITER ?? "signupsvc";
const shots = process.env.SHOTS ?? path.join(chainDir, "shots");
fs.mkdirSync(shots, { recursive: true });
const T = 45000;
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });

// ------------------------------------------------------------ the chain

/** The psibase command line, over the node's own socket. */
const P = (args, input) =>
    execFileSync(path.join(buildDir, "rust/release/psibase"), [...args, "-a", `http://${host}/`, "--proxy", `unix:${chainDir}/socket`], {
        cwd: buildDir,
        input,
        encoding: "utf8",
        stdio: ["pipe", "pipe", "pipe"],
    });
// EVERYTHING THE COMMAND LINE SENDS IS SIGNED: the accounts it makes authenticate with auth-sig and a key made for
// this run, and each push carries that key's signature and, where the chain was booted with a key (BOOT_KEY), the
// producer's account's (`root`, as which `psibase create` sends, is the producers', and their accounts prove it). So the
// same calls work on a chain with no `auth-any` (ProdDefault) and on one whose producer signs
// with nothing (DevDefault, where a signature nobody asked for is checked and then not needed).
const accountKey = path.join(os.tmpdir(), `signup-via-invite-${process.pid}-${Date.now().toString(36)}.key`);
execFileSync(path.join(buildDir, "rust/release/psibase"), ["key", "generate", "-o", accountKey], { stdio: ["ignore", "pipe", "pipe"] });
process.on("exit", () => fs.rmSync(accountKey, { force: true }));
const producerKey = process.env.BOOT_KEY;
if (producerKey && !fs.existsSync(producerKey)) {
    console.error(`there is no key file at ${producerKey} (BOOT_KEY)`);
    process.exit(2);
}
const blockKey = producerKey ? (process.env.BOOT_BLOCK_KEY ?? path.join(chainDir, "block.key")) : undefined;
if (blockKey && !fs.existsSync(blockKey)) {
    console.error(`the chain has BOOT_KEY, and there is no block-signing key at ${blockKey}, where boot-chain.sh puts it (BOOT_BLOCK_KEY names another file)`);
    process.exit(2);
}
const signing = ["--sign", accountKey, ...(producerKey ? ["--sign", producerKey] : [])];
const push = (actions) => P(["push", ...signing, "-"], JSON.stringify(actions));
/** What an action returned, from the trace of a transaction of that one action. */
const returned = (action) => {
    const trace = JSON.parse(P(["push", ...signing, "--trace", "json", "-"], JSON.stringify([action])));
    let found;
    const walk = (x) => {
        if (found !== undefined || !x || typeof x !== "object") return;
        if (!Array.isArray(x) && x.action?.method === action.method && x.retval != null) return void (found = x.retval);
        for (const v of Array.isArray(x) ? x : Object.values(x)) walk(v);
    };
    walk(trace);
    return found;
};
/** What only the node's admin may ask: over its socket. */
const admin = (pathAndQuery, service = "x-signup") =>
    JSON.parse(execFileSync("curl", ["-sS", "--unix-socket", `${chainDir}/socket`, `http://${service}.${host}${pathAndQuery}`], { encoding: "utf8" }));

/**
 * A request of this script's own. (The command line above runs while nothing else here does, and a connection
 * the node closed meanwhile is found closed only when it is used: asked once more.)
 */
const ask = async (url, options) => {
    try {
        return await fetch(url, options);
    } catch {
        await new Promise((r) => setTimeout(r, 300));
        return fetch(url, options);
    }
};
const text = async (service, query, headers = {}) => {
    const reply = await ask(`${S}://${service}.${root}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", ...headers }, body: query });
    const body = await reply.text();
    try {
        return { status: reply.status, ...JSON.parse(body) };
    } catch {
        return { status: reply.status, raw: body.slice(0, 300) };
    }
};
/**
 * An account's record with auth-sig, asked by a signed-in page of Home through its own host (the network's
 * queries are answered to who is signed in: the identity gate is on).
 */
const recordOf = async (page, name) => {
    const said = await page.evaluate(async (query) => {
        const reply = await fetch("/proxy/auth-sig/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
        return { status: reply.status, text: await reply.text() };
    }, `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`);
    try {
        return JSON.parse(said.text).data?.account;
    } catch {
        throw new Error(`auth-sig answered ${said.status}: ${said.text.slice(0, 200)}`);
    }
};
/** An invite's record, as a visitor with no session is told it (or, with `headers`, as that session is). */
const giftOf = async (id, headers = {}) => (await text("invite", `{ giftInvite(id: ${id}) { id inviter state account fuel gift label } }`, headers)).data?.giftInvite;

/**
 * A session of an account of the command line: the node's token for it, from a login signed with the account's key
 * (`psibase login`, which prints "bearer <token>"). The token is the network's, whichever app's host it is shown to.
 */
const loginAs = (account) => {
    const said = P(["login", "--sign", accountKey, account]).trim();
    const token = /^bearer (\S+)$/i.exec(said)?.[1];
    if (!token) throw new Error(`${account} was not signed in: ${said.slice(0, 200)}`);
    return token;
};

// WHAT THE NODE IS SET TO GIVE, read from the node and not written here: the gift is the operator's setting
// (x-signup, GET /config, the admin's to read); the fuel and the token's name are what the sign-up service says an
// invite made now carries (GET /status).
const GIFT = String(admin("/config").gift);
const { fuel: FUEL, unit: UNIT } = admin("/status");
if (!/^\d+(\.\d+)?$/.test(GIFT) || !/^\d+(\.\d+)?$/.test(FUEL ?? "") || !UNIT) throw new Error(`the node does not say what an invite carries: gift ${JSON.stringify(GIFT)}, fuel ${JSON.stringify(FUEL)}, unit ${JSON.stringify(UNIT)}`);
/** The invite page's one sentence for a HOST's invite (Invite/ui/src/rows.ts, `hostGives`), with the node's amounts. */
const HOST_GIVES = Number(GIFT) > 0 ? `A welcome gift from ${host}: ${GIFT} ${UNIT}, and ${FUEL} ${UNIT} of fuel to get started.` : `From ${host}: ${FUEL} ${UNIT} of fuel to get started.`;
const NO_GIFT = Number(GIFT) === 0;

// ---------------------------------------------------------- the visitor

const people = [];
const virtualPasskeys = async (context, page) => {
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    return cdp;
};
const watch = (page, log) => {
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => r.status() >= 400 && log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`));
};
/** One visitor: a browser profile of their own, with a device that has passkeys. */
const person = async (label) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
    const page = await context.newPage();
    const log = [];
    watch(page, log);
    // EVERYTHING THIS BROWSER SENDS, from every window of it: each request's address and its body.
    const sent = [];
    context.on("request", (request) => sent.push({ url: request.url(), body: request.postData() ?? "" }));
    await virtualPasskeys(context, page);
    const one = { context, page, log, sent, label };
    people.push(one);
    return one;
};

let n = 0;
let passed = 0;
const snap = async (page, name) => {
    const file = `${shots}/${String(++n).padStart(2, "0")}-${name}.png`;
    await page.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const step = async (p, label, fn) => {
    p.log.length = 0;
    try {
        const out = await fn(p.page);
        ++passed;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        for (const page of p.context.pages()) {
            console.log(`     at ${page.url()}  (${await snap(page, "fail")})`);
            console.log("     text: " + (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 500));
        }
        for (const l of p.log.slice(-25)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const bodyText = async (page) => (await page.locator("body").innerText()).replace(/\s+/g, " ");
/**
 * The requests of `p`'s browser that carry `secret`, in their address or their body, as it is or percent
 * encoded. (A fragment is not part of what a browser sends: an address is recorded as it goes on the wire.)
 */
const carrying = (p, secret) =>
    p.sent.filter(({ url, body }) => [secret, encodeURIComponent(secret)].some((form) => url.split("#")[0].includes(form) || body.includes(form))).map(({ url }) => url.split("#")[0].slice(0, 120));

/**
 * On an invite's own page: the name, "Create passkey", the vault's window (where the passkey is made),
 * and Home, signed in. Returns the window that ended in Home.
 */
const acceptInvite = async (p, name) => {
    const { page, context } = p;
    await page.waitForSelector("#handle", { timeout: T });
    await page.fill("#handle", name);
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), page.click('button[type="submit"]')]);
    watch(vault, p.log);
    // (The vault's window is another page of the same device: its passkeys are there too.)
    await virtualPasskeys(context, vault);
    const end = Date.now() + 120000;
    for (;;) {
        if (Date.now() > end) throw new Error(`the vault's window did not reach Home: it is at ${vault.url()}`);
        const at = new URL(vault.url());
        if (at.host === `home.${root}` && !at.pathname.startsWith("/common/enter")) break;
        // A passkey asked for before the device was there, or without a press: the page offers the press.
        if (await vault.locator("#act:not([hidden])").isVisible().catch(() => false)) await vault.click("#act").catch(() => {});
        await vault.waitForTimeout(300);
    }
    return vault;
};

// ============================================================== PART 1

const a = await person("A");

// (Before anything else: chain-cli.mjs says what each answer means.)
if (producerKey)
    await step(
        a,
        "what is the producers' needs the producer's account's signature: unsigned as root refused, unsigned create through the port refused, signed with the block key alone refused, signed with the producer's account's key taken",
        async () => producersSign({ run: P, bin: path.join(buildDir, "rust/release/psibase"), host, port, accountKey, producerKey, blockKey }),
    );
else await step(a, "a chain booted without a key: unsigned as root is taken, by the producer's account on auth-any", async () => producersOpen({ run: P }));
const A = `a${rand()}one`;
let inviteA;

await step(a, "the sign-up service's first page says who invites and what the invite carries", async (page) => {
    const before = admin("/inviter");
    check(before.ready === true && before.account === INVITER, `the inviting account is not ready: ${JSON.stringify(before)}`);
    a.madeBefore = before.made_total;
    // As the sign-in page sends a visitor who chose "Create an account": the app to go back to, and the page in it.
    await page.goto(`${S}://x-signup.${root}/?${new URLSearchParams({ app: "home", path: "/" })}`);
    await page.waitForSelector("#providers button", { timeout: T });
    const lede = (await page.locator("#lede").innerText()).trim();
    check(lede.includes(`@${INVITER} invites you`), `the page does not say who invites: "${lede}"`);
    if (!NO_GIFT) check(lede.includes(`${GIFT} ${UNIT} as a welcome gift`), `the page does not say the gift the operator set (${GIFT} ${UNIT}): "${lede}"`);
    else check(!lede.includes("welcome gift"), `the page speaks of a gift where the operator set none: "${lede}"`);
    check(lede.includes(`${FUEL} ${UNIT} of fuel to get started`), `the page does not say the fuel the node gives (${FUEL} ${UNIT}): "${lede}"`);
    await snap(page, "first-page");
    return lede;
});

await step(a, "the development provider vouches, and the visitor is at the invite's own address, from the operator's account", async (page) => {
    await page.click("#providers button >> nth=0");
    await page.waitForURL((url) => url.host === `invite.${root}` && url.pathname.startsWith("/i/"), { timeout: T });
    const at = new URL(page.url());
    check(/^\/i\/[0-9a-z]{1,7}$/.test(at.pathname), `not an invite's address: ${at.pathname}`);
    check(/^[A-Za-z0-9_-]{22}$/.test(at.hash.slice(1)), "the link's secret is not in the fragment");
    inviteA = parseInt(at.pathname.slice(3), 36);
    await page.waitForSelector("#handle", { timeout: T });
    const said = await bodyText(page);
    // A HOST'S INVITE NAMES THE HOST AND WHAT IT GIVES, in one sentence with the node's own amounts, and names no
    // account: not the one the host signs people up as (Invite/ui/src/rows.ts, `hostGives` and `headOf`).
    check(said.includes(`Welcome to ${host}`), `the invite's page does not welcome the visitor to ${host}: "${said.slice(0, 200)}"`);
    check(said.includes(HOST_GIVES), `the invite's page does not say "${HOST_GIVES}": "${said.slice(0, 300)}"`);
    if (NO_GIFT) check(!/welcome gift/i.test(said), "the invite's page speaks of a gift where none was set");
    check(!said.includes(`@${INVITER}`), `the invite's page names the account the host signs people up as: "${said.slice(0, 300)}"`);
    // The node made it, and never had its secret: no request to the sign-up service carried it.
    const secret = at.hash.slice(1);
    a.secret = secret;
    check(a.sent.length > 5, `only ${a.sent.length} requests of the browser were recorded`);
    check(carrying(a, secret).length === 0, `the link's secret was sent in a request: ${carrying(a, secret).join(" , ")}`);
    check(!a.log.some((l) => l.includes(secret)), "the link's secret is in a console line");
    const record = await giftOf(inviteA);
    check(record?.inviter === INVITER && record.state === "open", `the invite's record: ${JSON.stringify(record)}`);
    // The chain's record of the invite carries the node's amounts too.
    check(record.label === UNIT && Number(record.fuel) === Number(FUEL) && Number(record.gift) === Number(GIFT), `the invite's record does not carry what the node is set to give (gift ${GIFT} ${UNIT}, fuel ${FUEL} ${UNIT}): ${JSON.stringify(record)}`);
    await snap(page, "invite-page");
    return `invite ${at.pathname.slice(3)} (#${inviteA}) by ${record.inviter}: fuel ${record.fuel}, gift ${record.gift} ${record.label}`;
});

await step(a, `a name, a passkey in the vault's window, and Home, signed in as ${A}`, async (page) => {
    const home = await acceptInvite(a, A);
    a.home = home;
    await home.waitForFunction((name) => document.getElementById("me")?.textContent?.includes(name), A, { timeout: T });
    // ... nor did accepting it send the secret anywhere: not to the invite's host, the vault's, or Home's.
    check(carrying(a, a.secret).length === 0, `the link's secret was sent in a request while the invite was accepted: ${carrying(a, a.secret).join(" , ")}`);
    await snap(home, "home-signed-in");
    // THE WELCOME, as the dock itself holds it (`window.__home.welcome`). Its pages are apps' own, in a frame of the
    // dock: the dock's own text never names the inviter, so it is not looked for there (this line once said "no
    // welcome" of a dock that stood at the welcome's first page). Said, not required: Home's own walk holds it.
    await home.waitForFunction(() => !!window.__home?.welcome?.step, null, { timeout: 20000 }).catch(() => undefined);
    const welcome = await home.evaluate(() => (window.__home?.welcome ? JSON.parse(JSON.stringify(window.__home.welcome)) : null));
    return `Home says: "${(await home.locator("#me").innerText()).trim()}"; ${welcome?.step ? `the dock is in the welcome, at ${welcome.step.app}, from @${welcome.inviter}` : "the dock started no welcome"}`;
});

await step(a, `${A}'s recovery partner is the inviting account, and the invite is used`, async () => {
    const record = await recordOf(a.home, A);
    check(record, `${A} is not an account`);
    check(record.partner === INVITER, `the recovery partner of ${A} is ${record.partner}, not ${INVITER}`);
    const gift = await giftOf(inviteA);
    // (To a visitor: that it was used. Which account it made is its inviter's to read, below.)
    check(gift.state === "used" && gift.account === "", `the invite's record, to a visitor: ${JSON.stringify(gift)}`);
    const after = admin("/inviter");
    check(after.made_total === a.madeBefore + 1, `the sign-up service counted ${after.made_total - a.madeBefore} invites for one sign-up`);
    return `partner ${record.partner}; invites made by the node: ${after.made_total} (today ${after.made_today})`;
});

/** The amount A's own wallet shows for the network's token, in Home as A (the balance is told to its holder alone). */
const walletShows = async (home) => {
    await home.goto(`${S}://home.${root}/@tokens/`);
    const end = Date.now() + 90000;
    for (;;) {
        const frame = home.frames().find((f) => f.parentFrame() === home.mainFrame() && new URL(f.url() || "about:blank").host === `tokens.${root}`);
        const row = frame?.locator('main [data-testid="token-row"]').filter({ hasText: UNIT }).first();
        if (row && (await row.isVisible().catch(() => false))) return Number((await row.locator('[data-testid="token-amount"]').innerText()).replace(/,/g, ""));
        if (Date.now() > end) throw new Error(`the wallet did not come up in Home: the window is at ${home.url().slice(0, 120)}`);
        await home.waitForTimeout(300);
    }
};

await step(a, NO_GIFT ? "there is no gift to take" : `the gift (${GIFT} ${UNIT}) is in ${A}'s wallet, or waits to be taken`, async () => {
    // What still waits for the account, held by the invite service: the query that gives the page its claim.
    for (let i = 0; i < 20; ++i) {
        const claim = (await text("invite", `{ claim(id: ${inviteA}, account: "${A}") { amount } }`)).data?.claim;
        if (NO_GIFT) {
            check(!claim, `something waits where no gift was set: ${JSON.stringify(claim)}`);
            return "nothing waits";
        }
        if (!claim) {
            // NOTHING WAITS: then the gift is IN THE ACCOUNT, as its own wallet shows it. (The fault: an invite marked
            // used and nothing held, with a new account that was given nothing.)
            let shown;
            for (let j = 0; j < 20 && shown !== Number(GIFT); ++j) {
                shown = await walletShows(a.home);
                if (shown !== Number(GIFT)) await new Promise((r) => setTimeout(r, 500));
            }
            check(shown === Number(GIFT), `nothing waits for ${A}, and ${A}'s wallet shows ${shown} ${UNIT}, not the gift of ${GIFT}`);
            return `nothing waits for ${A} any more, and ${A}'s wallet shows ${shown} ${UNIT}`;
        }
        a.waits = claim;
        await new Promise((r) => setTimeout(r, 500));
    }
    check(Number(a.waits.amount) === Number(GIFT), `what waits is not the gift: ${JSON.stringify(a.waits)}`);
    return `${a.waits.amount} ${UNIT} still wait for ${A} (the sign-up did not take them)`;
});

// ============================================================== PART 2

const CAROL = `carol${rand()}`.slice(0, 10);
const DAVE = `dave${rand()}x`.slice(0, 10);
const B = `b${rand()}two`;
let inviteB;
let linkB;

await step(a, `${CAROL}, an account of the command line, makes a gift invite of her own`, async () => {
    const token = Number(returned({ sender: "prod", service: "genesis", method: "get_token", data: {} }));
    check(token > 0, "the chain has no network token");
    const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "0" });
    const pay = (to, units) => ({ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from: own("prod"), to, amount: { value: units }, memo: "for a test", data: "", flags: 0, terms: 0 } });
    for (const name of [CAROL, DAVE]) {
        P(["create", ...signing, "-k", accountKey, name]);
        push([pay({ trustee: "vserver", beneficiary: name, kind: 31, tag: "0" }, 50_000_000)]);
    }
    push([
        { sender: CAROL, service: "tokens", method: "accept", data: { token_id: token } },
        { sender: CAROL, service: "tokens", method: "setState", data: { token_id: token, state: 1 } },
    ]);
    push([pay(own(CAROL), 5_000_000)]);

    // The invite's key and the link's secret, as the invite app makes them (Invite/ui/src/link.ts).
    const { publicKey, privateKey } = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
    const spki = publicKey.export({ type: "spki", format: "der" });
    const pkcs8 = privateKey.export({ type: "pkcs8", format: "der" });
    const secret = crypto.randomBytes(16);
    const iv = crypto.randomBytes(12);
    const cipher = crypto.createCipheriv("aes-128-gcm", secret, iv);
    const sealed = Buffer.concat([iv, cipher.update(pkcs8), cipher.final(), cipher.getAuthTag()]).toString("base64url");
    const fingerprint = crypto.createHash("sha256").update(spki).digest();
    // (`InvPayload {fingerprint, secret}`, packed: a record of two members of no fixed size.)
    const u32 = (v) => Buffer.from(Uint32Array.of(v).buffer);
    const payload = Buffer.concat([u32(8), u32(8), u32(8 + fingerprint.length), fingerprint, Buffer.from(sealed)]);
    inviteB = crypto.randomBytes(4).readUInt32LE() || 7;
    // (The invite service's escrow type for an inviter's deposit: `Invite::kindDeposit`, the first kind a service may define.)
    const deposit = { trustee: "invite", beneficiary: CAROL, kind: Number(process.env.KIND_DEPOSIT ?? 16), tag: "0" };
    // What the invite service quotes her for the reserve (`quote.costUnits`, which is `invite::getGiftCost`): the
    // action names it, and the service takes it as named (gofractally/psibase#2673).
    const quoted = (await text("invite", `{ quote(inviter: "${CAROL}") { costUnits } }`, { Authorization: `Bearer ${loginAs(CAROL)}` })).data?.quote?.costUnits;
    check(/^[1-9]\d*$/.test(quoted ?? ""), `the invite service quoted ${CAROL} no cost: ${JSON.stringify(quoted)}`);
    push([
        { sender: CAROL, service: "invite", method: "openDeposits", data: {} },
        { sender: CAROL, service: "tokens", method: "transfer", data: { token_id: token, from: own(CAROL), to: deposit, amount: { value: 2_500_000 }, memo: "", data: "", flags: 0, terms: 0 } },
        { sender: CAROL, service: "invite", method: "giftInvite", data: { inviteId: inviteB, payload: payload.toString("hex"), fuel: { value: 1_000_000 }, gift: { value: 500_000 }, reserve: { value: Number(quoted) } } },
    ]);
    const record = await giftOf(inviteB);
    check(record?.inviter === CAROL && record.state === "open", `carol's invite: ${JSON.stringify(record)}`);
    linkB = `${S}://invite.${root}/i/${inviteB.toString(36)}#${secret.toString("base64url")}`;
    return `invite #${inviteB}: fuel ${record.fuel}, gift ${record.gift} ${record.label}`;
});

const consumed = (inviter) => `{ consumed(inviter: "${inviter}", last: 10) { edges { node { inviteId inviter account } } } }`;
let carolToken;
let daveToken;

await step(a, "before it is used, its maker is told of nothing, and nobody else is told anything", async () => {
    carolToken = loginAs(CAROL);
    daveToken = loginAs(DAVE);
    const hers = await text("invite", consumed(CAROL), { Authorization: `Bearer ${carolToken}` });
    check(!hers.errors && hers.data?.consumed?.edges?.length === 0, `carol, before: ${JSON.stringify(hers).slice(0, 300)}`);
    const his = await text("invite", consumed(CAROL), { Authorization: `Bearer ${daveToken}` });
    check(JSON.stringify(his).includes("permission denied"), `another account was answered: ${JSON.stringify(his).slice(0, 300)}`);
    return "carol: no rows; dave: permission denied";
});

const b = await person("B");
await step(b, `a second visitor opens her link and becomes ${B}: an account whose recovery partner is ${CAROL}`, async (page) => {
    await page.goto(linkB);
    await page.waitForSelector("#handle", { timeout: T });
    const said = await bodyText(page);
    check(said.includes(`@${CAROL} has invited you to ${host}`), `the invite's page: "${said.slice(0, 200)}"`);
    const home = await acceptInvite(b, B);
    b.home = home;
    await home.waitForFunction((name) => document.getElementById("me")?.textContent?.includes(name), B, { timeout: T });
    await snap(home, "home-second");
    const record = await recordOf(b.home, B);
    check(record?.partner === CAROL, `the recovery partner of ${B} is ${record?.partner}, not ${CAROL}`);
    // (And the first visitor's is still the operator's account: an invite's maker, each time.)
    check((await recordOf(b.home, A)).partner === INVITER, "the first account's partner changed");
    return `partner ${record.partner}`;
});

await step(b, `${CAROL} is told that her invite was used and which account it made; nobody else is`, async () => {
    let rows = [];
    for (let i = 0; i < 20 && rows.length === 0; ++i) {
        const hers = await text("invite", consumed(CAROL), { Authorization: `Bearer ${carolToken}` });
        check(!hers.errors, `carol was refused her own: ${JSON.stringify(hers).slice(0, 300)}`);
        rows = hers.data?.consumed?.edges ?? [];
        if (rows.length === 0) await new Promise((r) => setTimeout(r, 500));
    }
    check(rows.length === 1, `carol's rows: ${JSON.stringify(rows)}`);
    const node = rows[0].node;
    check(Number(node.inviteId) === inviteB && node.inviter === CAROL && node.account === B, `the event: ${JSON.stringify(node)}`);

    const refused = [];
    // Another account's session
    const his = await text("invite", consumed(CAROL), { Authorization: `Bearer ${daveToken}` });
    check(JSON.stringify(his).includes("permission denied") && !JSON.stringify(his).includes(B), `another account was told: ${JSON.stringify(his).slice(0, 300)}`);
    refused.push("another account");
    // No session at all
    const nobody = await text("invite", consumed(CAROL));
    check(JSON.stringify(nobody).includes("permission denied") && !JSON.stringify(nobody).includes(B), `a visitor was told: ${JSON.stringify(nobody).slice(0, 300)}`);
    refused.push("a visitor");
    // The new account itself, from its own page in Home (through Home's host, as Home reads an invite's record)
    const own = await b.home.evaluate(async (query) => {
        const reply = await fetch("/proxy/invite/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
        return `${reply.status} ${(await reply.text()).slice(0, 400)}`;
    }, consumed(CAROL));
    check(own.includes("permission denied") && !own.includes(`"account":"${B}"`), `the new account's page was told: ${own}`);
    refused.push("the new account's page in Home");
    // And the operator's invite is not carol's to read either
    const theirs = await text("invite", consumed(INVITER), { Authorization: `Bearer ${carolToken}` });
    check(JSON.stringify(theirs).includes("permission denied") && !JSON.stringify(theirs).includes(A), `carol was told of the operator's invite: ${JSON.stringify(theirs).slice(0, 300)}`);
    refused.push(`${CAROL} asking about ${INVITER}'s`);
    return `carol: invite #${node.inviteId} made ${node.account}; refused: ${refused.join(", ")}`;
});

await step(b, "which account an invite made is told to its inviter alone: not to a visitor, another account, or another app's page", async () => {
    const page36 = async (id, headers = {}) => (await ask(`${S}://invite.${root}/i/${id.toString(36)}`, { headers, cache: "no-store" })).text();
    const list = (inviter) => `{ giftInvites(inviter: "${inviter}") { id state account } }`;
    const names = (said) => [A, B].filter((name) => JSON.stringify(said).includes(name));
    // A VISITOR with no session, about both used invites: the record, the page, the gift that waits, the inviter's list.
    for (const [id, account, inviter] of [[inviteA, A, INVITER], [inviteB, B, CAROL]]) {
        const record = await giftOf(id);
        check(record?.state === "used" && record.account === "" && record.inviter === inviter, `a visitor's record of #${id}: ${JSON.stringify(record)}`);
        const document = await page36(id);
        check(document.includes('"state":"used"') && names(document).length === 0, `the page of #${id} names ${names(document)} to a visitor`);
        // (The gift is asked for by the account's name: who does not say it is told nothing.)
        for (const guess of [inviter, DAVE, "nobodyhere"]) {
            const claim = await text("invite", `{ claim(id: ${id}, account: "${guess}") { amount accept take } made(id: ${id}, account: "${guess}") }`);
            check(!claim.errors && claim.data?.claim === null && claim.data?.made === false, `a visitor naming ${guess} for #${id}: ${JSON.stringify(claim).slice(0, 300)}`);
        }
        // WHETHER IT MADE THE ACCOUNT IT DID is answered to that account's own session and the inviter's: a visitor
        // who names the right account is told what one who names a wrong one is.
        const made = await text("invite", `{ made(id: ${id}, account: "${account}") }`);
        check(!made.errors && made.data?.made === false, `a visitor naming ${account} for #${id}: ${JSON.stringify(made)}`);
        const listed = await text("invite", list(inviter));
        check(JSON.stringify(listed).includes("permission denied") && names(listed).length === 0, `a visitor was given ${inviter}'s list: ${JSON.stringify(listed).slice(0, 300)}`);
    }
    // ANOTHER ACCOUNT's session.
    const dave = { Authorization: `Bearer ${daveToken}` };
    const his = await giftOf(inviteB, dave);
    check(his?.state === "used" && his.account === "", `another account's record: ${JSON.stringify(his)}`);
    check(names(await page36(inviteB, dave)).length === 0, "the page names the account to another account");
    const hisList = await text("invite", list(CAROL), dave);
    check(JSON.stringify(hisList).includes("permission denied") && names(hisList).length === 0, `another account was given carol's list: ${JSON.stringify(hisList).slice(0, 300)}`);
    const hisMade = await text("invite", `{ made(id: ${inviteB}, account: "${B}") }`, dave);
    check(!hisMade.errors && hisMade.data?.made === false, `another account naming ${B} for #${inviteB}: ${JSON.stringify(hisMade)}`);
    // ANOTHER APP'S PAGE, signed in (Home, as the new account): the record without the account, and `made` is not
    // answered through another app's host, even of the account that asks.
    const through = await b.home.evaluate(async (query) => {
        const reply = await fetch("/proxy/invite/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
        return `${reply.status} ${(await reply.text()).slice(0, 400)}`;
    }, `{ giftInvite(id: ${inviteB}) { state account } made(id: ${inviteB}, account: "${B}") }`);
    check(through.includes('"state":"used"') && through.includes('"account":""') && through.includes('"made":false'), `Home's page was told: ${through}`);
    // THE INVITER's own session: the account, in the record, the list and the page.
    const carol = { Authorization: `Bearer ${carolToken}` };
    const hers = await giftOf(inviteB, carol);
    check(hers?.state === "used" && hers.account === B, `carol's record of her invite: ${JSON.stringify(hers)}`);
    const herList = await text("invite", list(CAROL), carol);
    check(!herList.errors && herList.data?.giftInvites?.some((row) => row.id === inviteB && row.account === B), `carol's list: ${JSON.stringify(herList).slice(0, 300)}`);
    check((await page36(inviteB, carol)).includes(`"account":"${B}"`), "carol's page of her invite does not name the account");
    const herMade = await text("invite", `{ made(id: ${inviteB}, account: "${B}") a: made(id: ${inviteB}, account: "${A}") b: made(id: ${inviteA}, account: "${A}") }`, carol);
    check(!herMade.errors && herMade.data?.made === true && herMade.data.a === false && herMade.data.b === false, `carol asking what her invite and the operator's made: ${JSON.stringify(herMade)}`);
    // (And the operator's invite is not hers.)
    const theirs = await giftOf(inviteA, carol);
    check(theirs?.account === "", `carol was told the account of the operator's invite: ${JSON.stringify(theirs)}`);
    return `a visitor, ${DAVE} and Home's page: used, no account; ${CAROL}: invite #${inviteB} made ${hers.account}`;
});

console.log(`\n${passed} passed, 0 failed`);
console.log(`accounts: ${A} (invited by ${INVITER}), ${B} (invited by ${CAROL}); screenshots in ${shots}`);
await browser.close();
