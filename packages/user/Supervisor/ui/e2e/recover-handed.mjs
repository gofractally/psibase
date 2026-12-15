// "RECOVER AN ACCOUNT", FOR AN ACCOUNT THAT IS BEING HANDED OVER (src/sign-in/handed-keys.ts, account.ts): an account
// that exists and that no key controls (the chain's key service has no record of it) is offered this passkey's keys,
// which the account's own authority sets; the same Recover press then signs the person in, and they act as it.
//
//   node recover-handed.mjs <https port>
//   env: PSIBASE_HOST, PSIBASE_CA (the CA's directory), SHOTS,
//        PSIBASE (the psibase command line) and CHAIN_DIR (the chain's directory, for its socket): how THIS walk stands
//          in for the account's own authority, on a test chain whose socket lets the tool act as the account;
//        HANDED (the account; default prod: the producer a test chain is booted with, which no key controls).
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core.
//
// THE ACCOUNT IS CHANGED BY THIS WALK AND NOT PUT BACK (it is controlled by a walk's virtual passkey afterwards): a
// chain made for the walk.
//
// The node's admin page, where a person pastes the block ("Producer account"), is another walk's: this one sets the
// keys with the chain's own tool, from the block as it was copied.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import path from "node:path";

import { HOME, T, carryOn, check, done, frameOf, needsNewAccounts, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const X = process.env.HANDED ?? "prod";
const cli = process.env.PSIBASE;
const socket = process.env.CHAIN_DIR && path.join(process.env.CHAIN_DIR, "socket");
if (!cli || !socket) {
    console.error("not started: PSIBASE (the psibase command line) and CHAIN_DIR (the chain's directory, for its socket) are how this walk sets the keys as the account");
    process.exit(2);
}
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
/** The chain's command line, as the node's own socket lets it act. A command that fails says what the node said. */
const P = (args, input) => {
    try {
        return execFileSync(cli, [...args, "-a", `http://${host}/`, "--proxy", `unix:${socket}`], { input, stdio: ["pipe", "pipe", "pipe"] }).toString();
    } catch (e) {
        throw new Error(`psibase ${args.slice(0, 3).join(" ")} failed: ${String(e.stderr ?? e.message).replace(/\s+/g, " ").trim().slice(-500)}`);
    }
};
const SUPERVISOR = originOf("supervisor");
const shot = (p, name) => p.page.screenshot({ path: `${shots}/${name}.png`, fullPage: true });
const words = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
/** A key's short id, worked out here apart from the page: SHA-256 over the DER bytes, 8 hex characters, in two groups. */
const shortId = (hex) => createHash("sha256").update(Buffer.from(hex, "hex")).digest("hex").slice(0, 8).replace(/^(....)/, "$1 ");
/** What the chain says of `name`: whether it is an account and by which service, and the key service's record of it. */
const standing = async (p, name) => {
    const ask = async (service, query) => (await (await p.context.request.post(`${originOf(service)}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: query })).json()).data;
    const account = (await ask("accounts", `{ getAccount(accountName: "${name}") { accountNum authService } }`))?.getAccount ?? null;
    const record = (await ask("auth-sig", `{ account(name: "${name}") { owner { key seq } active { key seq } } }`))?.account ?? null;
    return { account, record };
};
/** The supervisor's "Recover an account", as who is signed in in this browser; `name` typed and Continue pressed. */
const recoverAs = async (p, name) => {
    await p.page.goto(`${SUPERVISOR}/sign-in.html?${new URLSearchParams({ step: "account", intent: "recover", app: "home", path: "/" })}`);
    await p.page.locator("#acct-title", { hasText: "Recover an account" }).waitFor({ timeout: T });
    await p.page.fill("#acct-name", name);
    await p.page.locator('#acct-name-form button[type="submit"]:not([disabled])').click({ timeout: T });
};
/**
 * THE PASSKEY IS USED ON THE VAULT'S OWN PAGE: a press that needs it sends the person there, and they come back to
 * the sign-in page. `press` is made ONCE; the passkey is touched where the vault's page asks for it (its own button,
 * where it offers one); and `until` must then hold on the sign-in page with nothing pressed there again. Says how
 * many times the person was on the vault's page: a walk that is to hold the visit holds that it is one.
 */
const pressAndTouch = async (p, press, until, ms = 90000) => {
    const from = p.navigations.length;
    await press();
    for (const end = Date.now() + ms; !(await until().catch(() => false)); ) {
        if (Date.now() > end) throw new Error(`one press and the passkey did not get there: the person is at ${p.page.url().slice(0, 140)}, which says "${(await words(p.page.locator("#acct-title")).catch(() => "")) || "nothing"}"`);
        if (new URL(p.page.url()).host === `vault.${root}` && (await p.page.locator("#act:not([hidden])").isVisible().catch(() => false))) await p.page.click("#act").catch(() => {});
        await p.page.waitForTimeout(250);
    }
    return p.navigations.slice(from).filter((n) => n.top && n.url.startsWith(`${originOf("vault")}/passkey.html`)).length;
};
const handed = (p, what) => p.page.locator(`#view-account:not([hidden]) [data-handed="${what}"]`);
const atHome = (p, who) => async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === who;

await needsNewAccounts("recover-handed.mjs");
const p = await person({ width: 1100, height: 900 });
await p.context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: SUPERVISOR });
const A = `rh${rand()}`;
let block;

await step(p, `${A} makes an account (a person with a passkey in this browser). THE CHAIN: ${X} is an account, and the key service has no record of it`, async () => {
    await signUpAtWww(p, A);
    const at = await standing(p, X);
    check(at.account && at.account.accountNum === X, `${X} is no account on this chain: ${JSON.stringify(at)}`);
    check(at.record === null, `a key already controls ${X}: ${JSON.stringify(at.record).slice(0, 200)}`);
    return `${X}: ${JSON.stringify(at.account)}; the key service's record: none`;
});

await step(p, "Recover an account, for a name that is NO ACCOUNT: the page says there is no such account, and offers no keys", async () => {
    const nobody = `zz${rand()}`;
    await recoverAs(p, nobody);
    await p.page.locator("#acct-notice:not([hidden])").waitFor({ timeout: T });
    const said = await words(p.page.locator("#acct-notice"));
    check(said === `There is no account named ${nobody} that a key controls.`, `the page says: "${said}"`);
    check((await handed(p, "show").count()) === 0, "keys are offered for a name that is no account");
    return said;
});

await step(p, `Recover an account, for ${X}: the page says no key controls it and offers "Show this passkey's keys for ${X}"; nothing is asked of the passkey before the press`, async () => {
    await recoverAs(p, X);
    await handed(p, "show").waitFor({ timeout: T });
    check((await words(p.page.locator("#acct-title"))) === `No key controls ${X}`, `the title is "${await words(p.page.locator("#acct-title"))}"`);
    check((await words(handed(p, "show"))) === `Show this passkey's keys for ${X}`, `the button says "${await words(handed(p, "show"))}"`);
    check(/nothing of it to recover/.test(await words(p.page.locator("#acct-lede"))) && /being handed to you/.test(await words(p.page.locator("#acct-lede"))), `the page says: "${await words(p.page.locator("#acct-lede"))}"`);
    check(!(await p.page.locator("#acct-notice").isVisible()), `the page also says: "${await words(p.page.locator("#acct-notice"))}"`);
    await shot(p, "1-offer");
});

/** The keys screen, as it stands in `q`'s tab: its words, its two lines, and what Copy really puts on the clipboard. */
const keysShown = async (q) => {
    check(new URL(q.page.url()).origin === SUPERVISOR, `the keys are shown at ${q.page.url().slice(0, 120)}`);
    const lede = await words(q.page.locator("#acct-lede"));
    check(lede.includes(`These are this passkey's keys for ${X}`) && lede.includes(`Nothing changes until ${X}'s own authority sets them`) && lede.includes("an account you are being handed, not one you are trying to take"), `the page says: "${lede}"`);
    const body = await words(q.page.locator("#acct-list"));
    check(body.includes("paste them into the node's admin page, under Producer account") && body.includes("When they have been set, press Recover again."), `the page says: "${body}"`);
    // (Nothing is on the clipboard before the press that is this block: the walk puts a word of its own there first.)
    await q.page.evaluate(() => navigator.clipboard.writeText("not the keys"));
    await handed(q, "copy").click();
    await q.page.waitForFunction(() => document.querySelector('[data-handed="copy"]')?.textContent === "Copied", null, { timeout: T });
    const copied = await q.page.evaluate(() => navigator.clipboard.readText());
    check(/^\{"account":"[a-z0-9-]+","owner":\{"key":"[0-9a-f]+","seq":"0"\},"active":\{"key":"[0-9a-f]+","seq":"0"\}\}$/.test(copied), `the clipboard holds: ${copied.slice(0, 300)}`);
    const read = JSON.parse(copied);
    check(read.account === X && read.owner.key !== read.active.key, `the block is of ${read.account}, and its two keys are ${read.owner.key === read.active.key ? "one" : "two"}`);
    check((await handed(q, "block").textContent()) === copied, "what is shown under the fold is not what Copy copied");
    check(!(await handed(q, "block").isVisible()), "the raw block is shown without being asked for");
    const [owner, active] = [await words(handed(q, "owner")), await words(handed(q, "active"))];
    check(owner === `owner #0: ${shortId(read.owner.key)}` && active === `active #0: ${shortId(read.active.key)}`, `the page lists "${owner}" and "${active}"; the copied keys' ids are ${shortId(read.owner.key)} and ${shortId(read.active.key)}`);
    return { copied, said: `${owner}; ${active}; ${copied.length} characters on the clipboard` };
};

let blockOfA;
await step(p, `${A}, WHO HAS AN ACCOUNT AND TYPED THE NAME: ONE press, the passkey on the vault's own page, and back on the sign-in page THE KEYS ARE SHOWN (the press is not asked for again): owner and active by their short ids, in the admin page's form; the words say both things; Copy puts the one-line block on the clipboard, to the character`, async () => {
    const visits = await pressAndTouch(p, () => handed(p, "show").click(), () => handed(p, "owner").isVisible());
    check(visits === 1, `the person was on the vault's page ${visits} times for one press`);
    const shown = await keysShown(p);
    blockOfA = shown.copied;
    await shot(p, "2-keys");
    return shown.said;
});

await step(p, `BEFORE THE KEYS ARE SET, "Recover ${X}" signs nobody in: the chain has no record still, and the page offers the keys again`, async () => {
    await handed(p, "again").click();
    await handed(p, "show").waitFor({ timeout: T });
    check(new URL(p.page.url()).origin === SUPERVISOR, `the press led to ${p.page.url().slice(0, 120)}`);
    check((await standing(p, X)).record === null, "the page changed the chain");
});

// THE PERSON THE ACCOUNT IS HANDED TO, as they come: a browser with no account and no passkey. They give the account's
// name on the first screen, have no passkey for it, and say it is theirs to recover; a passkey is made for them, and
// the sign-in page goes to its Recover step FOR that account (its address names it, on this page's own word).
const h = await person({ width: 1100, height: 900 });
await h.context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: SUPERVISOR });
await step(h, `A PERSON WITH NO ACCOUNT gives ${X}'s name on the first screen, has no passkey for it, and presses "Recover it": the device is asked first and has none, "Make a passkey for ${X}" makes one, and the Recover step, entered for ${X}, offers the keys`, async () => {
    await h.page.goto(`${SUPERVISOR}/sign-in.html?${new URLSearchParams({ app: "home", path: "/" })}`);
    await h.page.waitForSelector("#view-welcome:not([hidden]) #start-name", { timeout: T });
    await h.page.fill("#start-name", X);
    await h.page.locator("#btn-create:not([disabled])").click({ timeout: T });
    // (The vault's page asks for the passkey of ${X}; this device has none.)
    await h.page.locator("#cancel:not([hidden])").click({ timeout: T });
    await h.page.locator('#below button:has-text("Recover it")').waitFor({ timeout: T });
    // THE DEVICE IS ASKED FOR A PASSKEY IT HAS, FIRST: it has none, the vault's page is left by its way back, and the
    // sign-in page offers, by name, to make one. Nothing is made before that press.
    // (The fault: a passkey made by "Recover it" itself, every time it is pressed.)
    await h.page.click('#below button:has-text("Recover it")');
    const make = h.page.locator('#below button:has-text("Make a passkey for")');
    let asked = false;
    for (const end = Date.now() + 90000; !(await make.isVisible().catch(() => false)); ) {
        if (Date.now() > end) throw new Error(`"Recover it" on a device with no passkey did not come to the offer to make one: the person is at ${h.page.url().slice(0, 140)}`);
        check(!(await handed(h, "show").isVisible().catch(() => false)), '"Recover it" went on with no passkey on the device and none asked for');
        if (new URL(h.page.url()).host === `vault.${root}`) {
            if (!asked && (await h.page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                await h.page.click("#act").catch(() => {});
                asked = true;
                await h.page.waitForTimeout(2500);
            } else if (asked && (await h.page.locator("#cancel:not([hidden])").isVisible().catch(() => false))) await h.page.click("#cancel").catch(() => {});
        }
        await h.page.waitForTimeout(250);
    }
    check((await words(make)) === `Make a passkey for ${X}`, `the button says "${await words(make)}"`);
    await pressAndTouch(h, () => make.click(), () => handed(h, "show").isVisible());
    const at = new URL(h.page.url());
    check(at.searchParams.get("intent") === "recover" && at.searchParams.get("account") === X, `the step was entered at ${at.search.slice(0, 200)}`);
    check((await words(h.page.locator("#acct-title"))) === `No key controls ${X}`, `the title is "${await words(h.page.locator("#acct-title"))}"`);
    await shot(h, "3-offer-entered-for-the-account");
});

await step(h, `THE STEP ENTERED FOR ${X}: ONE press, the vault's page once, and THE KEYS ARE SHOWN; they are this person's passkey's, not ${A}'s`, async () => {
    const visits = await pressAndTouch(h, () => handed(h, "show").click(), () => handed(h, "owner").isVisible());
    check(visits === 1, `the person was on the vault's page ${visits} times for one press`);
    const shown = await keysShown(h);
    block = shown.copied;
    check(JSON.parse(block).owner.key !== JSON.parse(blockOfA).owner.key && JSON.parse(block).active.key !== JSON.parse(blockOfA).active.key, "two passkeys were shown the same keys");
    await shot(h, "4-keys-entered-for-the-account");
    return shown.said;
});

let keyForm;
await step(h, `${X}'S OWN AUTHORITY SETS THE KEYS (the chain's tool, as ${X}, from the block as copied): auth-sig::setKeys(owner, active), then accounts::setAuthServ(auth-sig)`, async () => {
    const copied = JSON.parse(block);
    const pem = (hex) => `-----BEGIN PUBLIC KEY-----\n${Buffer.from(hex, "hex").toString("base64").match(/.{1,64}/g).join("\n")}\n-----END PUBLIC KEY-----\n`;
    const actions = (form) => JSON.stringify([
        { sender: X, service: "auth-sig", method: "setKeys", data: { owner: { key: form(copied.owner.key), seq: copied.owner.seq }, active: { key: form(copied.active.key), seq: copied.active.seq } } },
        { sender: X, service: "accounts", method: "setAuthServ", data: { authService: "auth-sig" } },
    ]);
    // WHICH FORM OF A KEY THE TOOL'S JSON TAKES is found here and said: hex of the DER bytes first, PEM if that is refused.
    let refusedHex = "";
    try {
        P(["push", "-"], actions((hex) => hex));
        keyForm = "hex of the DER bytes";
    } catch (e) {
        refusedHex = e.message;
        P(["push", "-"], actions(pem));
        keyForm = "PEM";
    }
    // (Asked by the one of the two who is signed in: the chain answers nobody else.)
    const now = await standing(p, X);
    check(now.account?.authService === "auth-sig" && now.record, `after the push: ${JSON.stringify(now).slice(0, 300)}`);
    check(String(now.record.owner.seq) === "0" && String(now.record.active.seq) === "0", `the record's sequence numbers: ${now.record.owner.seq}, ${now.record.active.seq}`);
    return `the tool's JSON took the keys as ${keyForm}${refusedHex ? ` (as hex it said: ${refusedHex.slice(-220)})` : ""}`;
});

await step(h, `"Recover ${X}" ON THE KEYS' SCREEN, the same press, ONCE: the passkey on the vault's page once, and the browser is signed in as ${X} in Home`, async () => {
    const landed = async () => new URL(h.page.url()).host === `home.${root}` || (new URL(h.page.url()).host === `supervisor.${root}` && (await h.page.locator("button.si-btn", { hasText: `Continue as ${X}` }).isVisible()));
    const visits = await pressAndTouch(h, () => handed(h, "again").click(), landed);
    check(visits === 1, `the person was on the vault's page ${visits} times for one press`);
    await carryOn(h, X, atHome(h, X), 90000);
    check((await h.page.evaluate(() => window.__home.account)) === X, "Home is not that account's");
    await shot(h, "5-signed-in");
});

await step(h, `ONE TRANSACTION AS ${X}, signed in this browser with the passkey's key: ${X} changes its dock in the App Store (adds the app, or removes one that is there), the node takes the transaction, and the store reads the change back from the chain`, async () => {
    const app = process.env.APP ?? "contacts";
    const pushes = [];
    h.context.on("response", (r) => {
        if (r.request().method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction")) pushes.push(r.status());
    });
    const storeAt = async () => {
        await h.page.goto(`${HOME}/@appstore/app/${app}`);
        await carryOn(h, X, atHome(h, X), 90000);
        for (const end = Date.now() + T; ; ) {
            const store = frameOf(h.page, "appstore");
            if (store && (await store.locator('[data-testid="add-app"], [data-testid="in-dock"]').count().catch(() => 0)) > 0) return store;
            if (Date.now() > end) throw new Error("the store's page did not come up in Home");
            await h.page.waitForTimeout(200);
        }
    };
    let store = await storeAt();
    const inDock = async (f) => (await f.locator('[data-testid="in-dock"]').count()) > 0;
    const was = await inDock(store);
    await store.locator(was ? '[data-testid="remove-app"]' : '[data-testid="add-app"]').click();
    await store.waitForSelector(was ? '[data-testid="add-app"]' : '[data-testid="in-dock"]', { timeout: T });
    check(pushes.length >= 1 && pushes.every((status) => status === 200), `the node's answers to what the browser pushed: ${JSON.stringify(pushes)}`);
    // (Read again from the chain, in a page loaded anew: the change is the chain's, not the page's own memory.)
    store = await storeAt();
    check((await inDock(store)) === !was, `after a reload ${app} is ${was ? "still" : "not"} in ${X}'s dock`);
    return `${app}: ${was ? "removed from" : "added to"} ${X}'s dock; ${pushes.length} transaction(s), each answered 200`;
});

await done();
