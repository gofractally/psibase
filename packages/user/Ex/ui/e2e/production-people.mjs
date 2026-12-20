// THE PRODUCTION WALK'S PEOPLE, on the chain the keeper holds (chain.mjs: a node with no test flag, its vault
// unlocked by the admin's passkey, the chain made through the admin page). Two people, each with a passkey device of
// their own (Chromium's virtual one, with PRF), enter by the network's front page:
//
//   1, 2. each signs up through the host's invite: ONE passkey made, in the vault's window, and they are in Home;
//   3, 4. each sends the other 1 of the network's token from the wallet, opened by its icon on Home's home screen:
//         ONE transaction each, pushed by their own browser, which the node took;
//   5, 6. each signs out in Home and signs in again: the passkey is presented at the vault's page and nowhere else;
//   7.    after signing in again the first sends 1 more: the key the new session holds signs.
//
// PROMPTS are counted where a page asks the device (`navigator.credentials.create` / `.get`), per person and flow.
// A press is made where the thing is drawn, in the window, with nothing over it; one that is not is a RED.
//
// Home's walk library (the keeper's copy of Home ui/e2e/lib.mjs, beside the cached playwright-core) makes the
// people and takes them through the sign-up pages; nothing of it is changed.
//
//       node production-people.mjs
import path from "node:path";
import { pathToFileURL } from "node:url";
import { isHashed } from "../../../Tokens/ui/e2e/names.mjs";
import { CA, HOST, OUT, PORT, handOff } from "./chain-lib.mjs";

const hand = handOff();
if (hand.admin?.development !== false) throw new Error(`this is not a production chain: admin.development = ${JSON.stringify(hand.admin?.development)}`);
process.argv[2] = String(PORT);
process.env.PSIBASE_HOST = HOST;
process.env.PSIBASE_CA = CA;
process.env.SHOTS = path.join(OUT, "shots");
const { person, step, check, carryOn, pressSignInAtWww, frameOf, root, HOME, T, done } = await import(pathToFileURL(path.join(OUT, "walk/lib.mjs")).href);

const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit, and of the READABLE kind, drawn until one is: about one name
// in eight of this shape is stored hashed, Tokens ui/e2e/names.mjs, and a run is not to differ from the next by that.)
const freeName = (prefix) => {
    for (let i = 0; i < 10000; i += 1) {
        const name = `${prefix}${letters(4)}${Math.floor(Math.random() * 90) + 10}`;
        if (!isHashed(name)) return name;
    }
    throw new Error(`no readable name was found under ${prefix} in 10000 tries`);
};
const A = freeName("al"), B = freeName("bo"); // prettier-ignore
const PSI = hand.chain.tokenId;
const reds = [];
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};

/** A person, with their prompts counted and their pushes kept. */
const one = async () => {
    const p = await person({ width: 1280, height: 900 });
    p.prompts = [];
    await p.context.exposeBinding("__walkPrompt", (source, kind) => void p.prompts.push({ kind, at: new URL(source.frame.url()).host.split(".")[0] }));
    await p.context.addInitScript(() => {
        const c = navigator.credentials;
        if (!c || c.__counted) return;
        const create = c.create.bind(c), get = c.get.bind(c);
        c.create = (o) => (window.__walkPrompt?.("create"), create(o));
        c.get = (o) => (window.__walkPrompt?.("get"), get(o));
        c.__counted = true;
    });
    p.pushes = [];
    p.context.on("response", async (response) => {
        if (response.request().method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
        const entry = { status: response.status(), text: "" };
        p.pushes.push(entry);
        entry.text = await response.text().catch(() => "");
    });
    return p;
};
const said = (prompts) => prompts.map((x) => `${x.kind}@${x.at}`).join(", ") || "none";
/** A press where the thing is drawn: in the window without scrolling, nothing over it. `scope`: a page or a frame. */
const press = async (p, scope, selector, what) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    // (Where it comes to rest: a menu slides in. Its box once two looks agree.)
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await p.page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    const vp = p.page.viewportSize();
    check(box, `${what} is not drawn`);
    if (!(box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width)) red(`NOT IN THE WINDOW without scrolling: ${what} (y ${Math.round(box.y)} to ${Math.round(box.y + box.height)} of ${vp.height})`);
    const onTop = await loc.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    });
    if (!onTop) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}`);
    await p.page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
};
const atHome = async (p, who) => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account).catch(() => undefined)) === who;

const signsUp = async (p, name) => {
    const from = p.prompts.length;
    await pressSignInAtWww(p.page);
    p.arrived = undefined;
    await carryOn(p, name, async () => p.arrived !== undefined && (await atHome(p, name)), 150000);
    const asked = p.prompts.slice(from);
    const keys = (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials;
    check(keys.length === 1, `the device has ${keys.length} passkeys after the sign-up`);
    check(keys[0].rpId === HOST || keys[0].rpId.endsWith(`.${HOST}`), `the passkey is for ${keys[0].rpId}`);
    check(asked.filter((x) => x.kind === "create").length === 1, `the sign-up made ${asked.filter((x) => x.kind === "create").length} passkeys: ${said(asked)}`);
    check(asked.every((x) => x.at === "vault"), `a passkey was asked for outside the vault's page: ${said(asked)}`);
    return `${name}: in Home; passkey for ${keys[0].rpId}; prompts: ${said(asked)}`;
};

/**
 * The wallet in the person's Home: one of every account's apps, opened by its icon on Home's home screen (with an
 * app in front, the home screen is behind the network's menu and its row "Home").
 */
const wallet = async (p, name) => {
    if (!frameOf(p.page, "tokens") || (await p.page.evaluate(() => window.__home?.active)) !== "tokens") {
        if (await p.page.evaluate(() => window.__home?.active ?? null)) {
            await press(p, p.page, "#net", "Home's bar: the network's menu");
            await p.page.waitForSelector("#panel-net.open", { timeout: T });
            await press(p, p.page, '#panel-net.open [data-do="desktop"]:visible', 'the menu: "Home"');
        }
        const icon = p.page.locator('#launcher-root:not([hidden]) #track .slot[data-key="tokens"] .launch');
        await icon.waitFor({ state: "visible", timeout: T });
        // (The menu goes from over the home screen as it closes: the icon is pressed once it is what the window
        // shows there. Waited for no longer than 5 s: what is over it then, the press says.)
        await p.page
            .waitForFunction(
                () => {
                    const icon = document.querySelector('#track .slot[data-key="tokens"] .launch');
                    if (!icon) return false;
                    const r = icon.getBoundingClientRect();
                    const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
                    return !!at && (icon === at || icon.contains(at) || at.contains(icon));
                },
                null,
                { timeout: 5000 },
            )
            .catch(() => {});
        await press(p, p.page, icon, "the home screen: the wallet's icon");
    }
    await p.page.waitForFunction(() => window.__home?.active === "tokens", null, { timeout: T });
    for (const end = Date.now() + 90000; ; ) {
        const frame = frameOf(p.page, "tokens");
        const row = frame?.locator(`main [data-testid="token-row"][data-token="${PSI}"]`);
        if (row && (await row.isVisible().catch(() => false))) {
            check((await p.page.evaluate(() => window.__home?.account)) === name, `the dock is not ${name}'s`);
            p.wallet = frame;
            return row;
        }
        check(Date.now() < end, `${name}'s wallet did not come up in Home`);
        await p.page.waitForTimeout(300);
    }
};
const amountOf = async (row) => Number((await row.locator('[data-testid="token-amount"]').innerText()).replace(/,/g, ""));
const sends = async (p, name, to) => {
    const row = await wallet(p, name);
    const had = await amountOf(row);
    const from = p.pushes.length, asked = p.prompts.length;
    await press(p, p.wallet, p.wallet.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }), "the wallet: Send");
    await p.wallet.fill("#send-to", to);
    await p.wallet.fill("#send-amount", "1");
    await press(p, p.wallet, p.wallet.locator("main").getByRole("button", { name: "Send", exact: true }), "the wallet's form: Send");
    await p.wallet.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
    const sent = p.pushes.slice(from);
    check(sent.length === 1, `${name}'s browser pushed ${sent.length} transactions for one Send`);
    check(sent[0].status === 200, `the node answered the push ${sent[0].status}: ${sent[0].text.slice(0, 200)}`);
    await p.wallet.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
    const left = await amountOf(await wallet(p, name));
    check(left === had - 1, `${name} had ${had} and has ${left}`);
    return `one push, answered ${sent[0].status}; ${name}: ${had} -> ${left}; prompts: ${said(p.prompts.slice(asked))}`;
};
const signsOutAndIn = async (p, name) => {
    const { page } = p;
    await page.goto(`${HOME}/`);
    await page.waitForFunction((who) => window.__home?.account === who, name, { timeout: T });
    await press(p, page, "#me", "Home's bar: the account's button");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await press(p, page, '#panel-me.open [data-do="sign-out"]:visible', "the account's menu: Sign out");
    const out = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
    let end = Date.now() + 60000;
    while (!(await out())) {
        check(Date.now() < end, `signing out did not end in Home as nobody: ${page.url().slice(0, 120)}`);
        if (await page.locator("#leave-go").isVisible().catch(() => false)) await page.click("#leave-go").catch(() => {});
        await page.waitForTimeout(300);
    }
    const from = p.prompts.length, went = p.navigations.length;
    await press(p, page, '#welcome [data-do="sign-in"]:visible', "Home, signed out: Sign in");
    end = Date.now() + 90000;
    let typed = false;
    const did = [];
    while (!(await atHome(p, name))) {
        check(Date.now() < end, `the sign-in did not end in Home as ${name} (did: ${did.join(", ") || "nothing"}); the tab is at ${page.url().slice(0, 120)}`);
        const go = page.locator("button.si-btn", { hasText: `Log in as ${name}` });
        if (await go.isVisible().catch(() => false)) {
            await go.click().catch(() => {});
            did.push("Log in as");
        } else if (!typed && (await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
            await page.fill("#start-name", name);
            await page.click("#btn-create");
            typed = true;
            did.push("typed the name");
        } else if (await page.locator("#act:not([hidden])").isVisible().catch(() => false)) {
            await page.click("#act").catch(() => {});
            did.push("pressed the vault's button");
        }
        await page.waitForTimeout(300);
    }
    const asked = p.prompts.slice(from);
    check(asked.some((x) => x.kind === "get"), `the passkey was not presented (did: ${did.join(", ")})`);
    check(asked.every((x) => x.at === "vault"), `the passkey was asked for outside the vault's page: ${said(asked)}`);
    const way = p.navigations.slice(went).filter((n) => n.top).map((n) => new URL(n.url).host.split(".")[0]);
    check(way.every((host) => ["home", "www", "supervisor", "vault"].includes(host)), `the sign-in went by ${way.join(" > ")}`);
    return `${did.join(", ")}; by ${[...new Set(way)].join(" > ")}; prompts: ${said(asked)}`;
};

const a = await one();
const b = await one();
await step(a, `1. ${A} signs up by passkey from the front page and is in Home`, () => signsUp(a, A));
await step(b, `2. ${B}, on another device, the same`, () => signsUp(b, B));
await step(a, `3. ${A} sends ${B} 1 from the wallet, opened by its icon on Home's home screen: ONE transaction, which the node took`, () => sends(a, A, B));
await step(b, `4. ${B} sends ${A} 1: ONE transaction of ${B}'s own`, () => sends(b, B, A));
await step(a, `5. ${A} signs out in Home and signs in again by passkey`, () => signsOutAndIn(a, A));
await step(b, `6. ${B} signs out and in again`, () => signsOutAndIn(b, B));
await step(a, `7. from the new session ${A} sends 1 more`, () => sends(a, A, B));
console.log(`prompts in all: ${A}: ${said(a.prompts)}; ${B}: ${said(b.prompts)}`);
await step(a, "every press was made where the thing is drawn: in the window, nothing over it", async () => check(reds.length === 0, `${reds.length} RED: ${reds.join(" | ")}`), false);
await done();
