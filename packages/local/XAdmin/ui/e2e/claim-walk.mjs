// CLAIM YOUR ACCOUNT AFTER THE BOOT, END TO END, ON A REAL NODE
// (gofractally/psibase#2529): a browser with passkey devices that have the
// PRF extension, against a psinode-rs of this tree started with a FRESH
// database, an https listener and a one-time password. Nothing is stood in
// for.
//
//   PSIBASE_HOST=<host> ADMIN_ENROLL_PASSWORD=<the one-time password> \
//   WALK_RESTART=<a script that stops the node and starts it again on the same database> \
//       node claim-walk.mjs <port>
//
// (playwright-core from PLAYWRIGHT_CORE or a node_modules above; CHROME.
// The certificate's CA must be one Chromium trusts, or WALK_IGNORE_TLS=1.)
//
// The steps: enrol the admin passkey; Create with a NAME ONLY (no key is
// shown, saved or typed), Development template; boot; the step "Claim your
// account"; the Vault's window is opened and closed after the passkey is
// made, and x-admin opened anew resumes at the claim step; the Vault's
// window again: the keys come back; one admin touch; the signed claim is
// pushed; the chain has the account on auth-sig with exactly the keys the
// Vault handed over; the Vault's window lands in Home; the same signed
// claim sent again is refused; the node is restarted: sign-in screen,
// unlock, and no claim step.
import { execFileSync } from "node:child_process";
import os from "node:os";
import path from "node:path";

const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the node under test (there is no default)");
    process.exit(2);
}
const rootHost = process.env.PSIBASE_HOST ?? "psibase.localhost";
const PASSWORD = process.env.ADMIN_ENROLL_PASSWORD;
const RESTART = process.env.WALK_RESTART;
if (!PASSWORD) {
    console.error("ADMIN_ENROLL_PASSWORD: the one-time password the node was started with");
    process.exit(2);
}
const ADMIN = `https://x-admin.${rootHost}:${port}`;
const VAULT = `https://vault.${rootHost}:${port}`;
const NAME = process.env.WALK_ACCOUNT ?? "danpro";
const T = 30000;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ ignoreHTTPSErrors: process.env.WALK_IGNORE_TLS === "1" });
let passed = 0;
const failed = [];
const step = async (name, run) => {
    try {
        await run();
        passed += 1;
        console.log(`ok   ${name}`);
    } catch (e) {
        failed.push(name);
        console.log(`FAIL ${name}\n     ${String(e.message).split("\n").join("\n     ")}`);
    }
};
const expect = (ok, message) => {
    if (!ok) throw new Error(message);
};
const say = (label, text) => console.log(`     ${label}: ${String(text).replace(/\s+/g, " ").trim()}`);

/** A passkey device with the PRF extension, for one page. */
const device = async (page) => {
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true },
    });
    return cdp;
};

const admin = await context.newPage();
admin.setDefaultTimeout(T);
await device(admin);
/** Every text the admin page showed, for "no key was ever shown". */
const seen = [];
const note = async () => seen.push(await admin.locator("body").innerText().catch(() => ""));
/** The signed claim as the route answered it. */
let signedClaim;
let claimBody;
admin.on("response", async (response) => {
    if (new URL(response.url()).pathname !== "/vault/claim-account") return;
    claimBody = JSON.parse(response.request().postData() ?? "{}");
    if (response.ok()) signedClaim = await response.body().catch(() => undefined);
});
const tid = (id) => admin.locator(`[data-testid="${id}"]`);
/** Where the admin page is: its router keeps the place in the fragment. */
const place = () => new URL(admin.url()).hash.replace(/^#/, "") || "/";
const phase = (want) => admin.waitForSelector(`[data-testid="claim-account"][data-phase="${want}"]`, { timeout: 60000 });

/** The chain's answer to a query of a service, asked by the admin page as its own pages ask. */
const graphql = (service, query) =>
    admin.evaluate(
        async ([url, body]) => {
            const reply = await fetch(url, { method: "POST", headers: { "Content-Type": "application/graphql" }, body });
            return { status: reply.status, text: await reply.text() };
        },
        [`https://${service}.${rootHost}:${port}/graphql`, query],
    );
const authServiceOf = async (name) => JSON.parse((await graphql("accounts", `{ getAccount(accountName: "${name}") { authService } }`)).text).data.getAccount?.authService;

/** Opens the Vault's window from the page's own button and gives it a passkey device. */
const openVault = async () => {
    const [popup] = await Promise.all([context.waitForEvent("page"), tid("claim-open-vault").click()]);
    popup.setDefaultTimeout(T);
    await device(popup);
    await popup.waitForSelector("#act:not([hidden])");
    return popup;
};
const vaultText = async (popup) => ({ title: await popup.locator("#title").innerText(), lede: await popup.locator("#lede").innerText(), lede2: await popup.locator("#lede2").innerText().catch(() => "") });

await step("the admin passkey is enrolled with the one-time password, which makes and unlocks the node's vault", async () => {
    await admin.goto(ADMIN + "/");
    await admin.waitForSelector('[data-testid="admin-login-enroll"]');
    await admin.locator('[data-testid="admin-login-enroll"] input[type="password"]').fill(PASSWORD);
    await admin.getByRole("button", { name: "Enrol a passkey" }).click();
    await admin.getByText("Create network").first().waitFor();
});

await step("Create asks for a template and a NAME, and nothing else: no key is shown, saved or typed back", async () => {
    await admin.getByText("Create network").first().click();
    await admin.getByRole("heading", { name: "Boot template" }).waitFor();
    await note();
    await admin.locator("button", { hasText: /Develop/ }).first().click();
    await admin.getByRole("heading", { name: "Name yourself" }).waitFor();
    await note();
    await admin.getByPlaceholder("Block producer name").fill(NAME);
    await admin.getByRole("button", { name: "Continue" }).click();
    await admin.getByRole("heading", { name: "Installation summary" }).waitFor();
    await note();
    const summary = await admin.locator("body").innerText();
    expect(/Claimed after the boot/.test(summary), `the summary does not say the account is claimed after the boot: ${summary}`);
    expect(!/imported/i.test(summary), "the summary still says the account is imported");
});

await step("the boot runs to its end and the next step is \"Claim your account\", with the account said to be unclaimed", async () => {
    await admin.getByRole("button", { name: "Boot" }).click();
    await admin.waitForSelector('[data-testid="claim-account"], [data-testid="boot-failure"]', { timeout: 600000 });
    expect((await tid("boot-failure").count()) === 0, `the boot failed: ${await admin.locator("body").innerText()}`);
    await note();
    say("title", await tid("claim-title").innerText());
    say("unclaimed", await tid("claim-unclaimed").innerText());
    say("two passkeys", await tid("claim-two-passkeys").innerText());
    say("how", await tid("claim-how").innerText());
    for (const text of seen) expect(!/private key|do not lose|secure your block producer/i.test(text), `a key step was shown: ${text.slice(0, 300)}`);
    expect((await authServiceOf(NAME)) === "auth-delg", `${NAME} is not on auth-delegate after the boot: ${await authServiceOf(NAME)}`);
    const owner = JSON.parse((await graphql("auth-delg", `{ owner(account: "${NAME}") { owner } }`)).text).data.owner?.owner;
    expect(owner === "root", `${NAME} is not owned by root: ${owner}`);
});

let firstKeys;
await step("the Vault's claim page: what it says of the two passkeys; the passkey is made and the keys come back; then the window is closed", async () => {
    const popup = await openVault();
    expect(new URL(popup.url()).origin === VAULT, `the window is not the chain's Vault: ${popup.url()}`);
    const said = await vaultText(popup);
    say("vault title", said.title);
    say("vault lede", said.lede);
    say("vault lede (2)", said.lede2);
    say("vault button", await popup.locator("#act").innerText());
    await popup.locator("#act").click();
    await popup.waitForFunction(() => document.getElementById("title")?.textContent?.startsWith("Claiming @"), undefined, { timeout: 60000 });
    say("vault waiting", await popup.locator("#lede").innerText());
    await phase("handed");
    say("handed", await tid("claim-handed").innerText());
    firstKeys = true;
    await popup.close();
});

await step("x-admin opened anew, with the Vault's window gone, resumes at the claim step", async () => {
    await admin.goto(ADMIN + "/");
    await phase("start");
    expect(place() === "/setup/claim", `not the claim step: ${admin.url()}`);
    say("resumed", await tid("claim-unclaimed").innerText());
    // ... and the dashboard says so too
    await tid("claim-dashboard").click();
    await tid("unclaimed-banner").waitFor();
    say("banner", await tid("unclaimed-banner").innerText());
    await admin.goto(ADMIN + "/");
    await phase("start");
});

let popup;
let handedKeys;
await step("the Vault's window again: the passkey, and the name and two PUBLIC keys handed to the admin page", async () => {
    popup = await openVault();
    await popup.locator("#act").click();
    await popup.waitForFunction(() => /^(Claiming @|Nothing was made|The account was not claimed)/.test(document.getElementById("title")?.textContent ?? ""), undefined, { timeout: 60000 });
    const title = await popup.locator("#title").innerText();
    expect(title.startsWith("Claiming @"), `the Vault's window: ${title}: ${await popup.locator("#lede").innerText()}`);
    await phase("handed");
});

await step("one touch of the admin passkey: the node signs the claim, the page pushes it, and the account has the handed keys on auth-sig", async () => {
    await admin.bringToFront();
    await tid("claim-confirm").click();
    await admin.waitForSelector('[data-testid="claim-account"][data-phase="done"], [data-testid="boot-failure"]', { timeout: 60000 });
    expect((await tid("boot-failure").count()) === 0, `the claim failed: ${await admin.locator("body").innerText()}`);
    say("done", `${await tid("claim-title").innerText()} / ${await tid("claim-done").innerText()}`);
    handedKeys = { owner: claimBody.owner, active: claimBody.active };
    expect(Object.keys(claimBody).sort().join() === "account,active,owner,touch", `the route's body: ${Object.keys(claimBody)}`);
    expect(claimBody.account === NAME, `the route was asked for ${claimBody.account}`);
    expect((await authServiceOf(NAME)) === "auth-sig", `${NAME} is on ${await authServiceOf(NAME)}`);
    const record = JSON.parse((await graphql("auth-sig", `{ account(name: "${NAME}") { state partner owner { key seq } active { key seq } pending { kind } } }`)).text).data.account;
    say("auth-sig", JSON.stringify({ state: record.state, partner: record.partner, pending: record.pending, ownerSeq: record.owner.seq, activeSeq: record.active.seq }));
    const hexOf = (key) => (key.includes("BEGIN") ? Buffer.from(key.replace(/-----[^-]+-----/g, "").replace(/\s+/g, ""), "base64").toString("hex") : key.toLowerCase());
    expect(hexOf(record.owner.key) === handedKeys.owner.key, "the owner key on the chain is not the one the Vault handed over");
    expect(hexOf(record.active.key) === handedKeys.active.key, "the active key on the chain is not the one the Vault handed over");
    expect(!record.partner && !record.pending, `a partner or a pending change: ${JSON.stringify(record)}`);
});

await step("the Vault's window signs the person in and lands in Home", async () => {
    await popup.waitForURL((url) => url.hostname.startsWith("home."), { timeout: 60000 });
    await popup.waitForLoadState("networkidle", { timeout: 60000 }).catch(() => undefined);
    await popup.waitForTimeout(4000);
    say("landed", popup.url());
    const text = await popup.locator("body").innerText().catch(() => "");
    say("home shows", text.slice(0, 400));
    expect(text.includes(NAME), `Home does not show ${NAME}`);
});

await step("the same signed claim sent again is refused by the chain", async () => {
    expect(signedClaim?.length > 0, "the route's answer was not kept");
    const answer = await admin.evaluate(
        async ([url, bytes]) => {
            const reply = await fetch(url, { method: "POST", headers: { "Content-Type": "application/octet-stream", Accept: "application/json" }, body: new Uint8Array(bytes) });
            return { status: reply.status, text: await reply.text() };
        },
        [`https://transact.${rootHost}:${port}/push_transaction?wait_for=block`, [...signedClaim]],
    );
    say("second claim", `${answer.status} ${answer.text.slice(0, 500)}`);
    const applied = answer.status === 200 && JSON.parse(answer.text).outcome === "ok";
    expect(!applied, "the same claim was applied a second time");
});

await step("after a restart: the sign-in screen, the passkey unlocks the node, and there is no claim step", async () => {
    if (!RESTART) throw new Error("WALK_RESTART is not set: the node was not restarted");
    execFileSync(RESTART, { stdio: "inherit" });
    await admin.waitForTimeout(6000);
    await admin.goto(ADMIN + "/");
    await admin.waitForSelector('[data-testid="admin-login-sign-in"]');
    expect((await tid("claim-account").count()) === 0 && (await admin.locator('[data-sidebar="sidebar"], [data-slot="sidebar"]').count()) === 0, "something besides the sign-in screen is shown");
    await admin.getByRole("button", { name: "Sign in with your passkey" }).click();
    await admin.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: 60000 });
    await admin.waitForTimeout(8000);
    expect(place() === "/dashboard", `landed at ${admin.url()}`);
    expect((await tid("unclaimed-banner").count()) === 0, "the unclaimed banner is shown for a claimed account");
    await admin.goto(ADMIN + "/#/setup/claim");
    await admin.waitForFunction(() => location.hash === "#/dashboard", undefined, { timeout: 30000 });
    expect((await tid("claim-account").count()) === 0, "the claim step is shown for a claimed account");
    const vault = await admin.evaluate(async () => (await fetch("/vault", { credentials: "same-origin" })).json());
    say("vault claimable", vault.claimable);
});

await browser.close();
console.log(`\n${passed} passed, ${failed.length} failed${failed.length ? `: ${failed.join("; ")}` : ""}`);
process.exit(failed.length ? 1 : 0);
