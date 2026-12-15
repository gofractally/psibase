// THE HAND-OVER OF THE PRODUCER'S ACCOUNT, BOTH HALVES, end to end: on a chain made by the admin page's Create (the
// Production set, a node with no test flag), the operator opens sign-up and pays the miner's pot while the node
// still holds the producer's account; then A PERSON, in a browser of their own with a passkey of their own, asks the
// network's sign-in page for that passkey's keys for the producer's account ("Recover an account"), the operator
// pastes them into the admin page and hands the account over with one touch, and the person presses Recover again
// and is in Home AS THE PRODUCER'S ACCOUNT, from whose Wallet they then pay the miner's pot.
//
// No key is made by this walk and none is written anywhere: the person's keys are the ones their (virtual) passkey
// derives in the Vault's page; the admin page is given public keys only.
//
//   node production-handover.mjs <build-dir> <https-port> <chain-dir>
//   PSIBASE_HOST, PSIBASE_CA   as production-walk.mjs (part 1, which this runs first, in this process)
//   TWO_PRESSES=1              where a press is lost across the visit to the vault's page (the sign-in page's
//                              open fault, 2026-12-14), press again and say so, instead of failing there
//   EXPORT_UPGRADE=<dir>       then, as the producer in their own browser: "Export signing key" at the keys
//                              screen, the key file the Vault's page gives SAVED TO DISK, and with it and the
//                              command line an upgrade of Mining from <dir> (index.json and a Mining.psi whose
//                              page says "(Upgraded.)" and whose faucet rule `freshness` is 24). THE EXPORTED
//                              KEY IS ON DISK DURING THAT RUN; the walk deletes it at its end.
// Run from a directory that holds node_modules/playwright-core, part 1 as production-walk-node.mjs, Home's
// e2e/lib.mjs and apps.txt, as tools/landing/production-walk.sh lays them out.
//
//   WALK_BROWSER=webkit        both browsers are Playwright's WebKit, each with a software passkey (Vault/e2e/
//                              soft-passkey.mjs) in place of a device. On a name WebKit takes as ONE site
//                              (<name>.lvh.me; never *.localhost). There: Copy is not read back from the clipboard
//                              (the block is read from the page), and the Wallet's send is not walked.
//   SECOND_TAKE=0              leave out the step that shows the keys a second time before the paste
// NOT SHOWN: a real passkey device (Chromium's virtual one, with PRF); Safari; an act of `root`'s from a page.
// Each step names the fault it catches.
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const [build, port, chainDir] = process.argv.slice(2);
if (!build || !/^\d+$/.test(port ?? "") || !chainDir || !process.env.PSIBASE_CA) {
    console.error("usage: PSIBASE_CA=<the CA's directory> node production-handover.mjs <build-dir> <https-port> <chain-dir>");
    process.exit(2);
}
const TWO_PRESSES = process.env.TWO_PRESSES === "1";
const UPGRADED = process.env.EXPORT_UPGRADE;
if (UPGRADED && !fs.existsSync(path.join(UPGRADED, "Mining.psi"))) {
    console.error(`EXPORT_UPGRADE names ${UPGRADED}, which holds no Mining.psi`);
    process.exit(2);
}
const one = await import("./production-walk-node.mjs");
const handOff = await one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: "prod", openSignup: true });
process.on("exit", () => {
    if (process.env.KEEP_RUNNING === "1") return void console.log(`the node is left running (pid ${handOff.node.pid})`);
    try {
        process.kill(handOff.node.pid);
    } catch {}
});
if (handOff.walk.failed.length || !handOff.signup.open) {
    console.log(`part 1 did not leave a chain with sign-up open (${handOff.walk.failed.join("; ") || handOff.signup.openWhy}): the hand-over is not walked`);
    process.exit(1);
}
process.argv[2] = String(handOff.network.httpsPort);
process.env.PSIBASE_HOST = handOff.network.host;
process.env.PSIBASE_CA = path.dirname(handOff.network.caCert);
const { person, step, check, carryOn, frameOf, root, HOME, T, shots, done } = await import("./lib.mjs");

const PRODUCER = handOff.chain.producer;
const host = handOff.network.host;
const WEBKIT = process.env.WALK_BROWSER === "webkit";
/** In WebKit: a person's own browser profile of part 1's WebKit, with a software passkey device of its own. */
const webkitPerson = async () => {
    const context = await one.walk().browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1280, height: 900 } });
    const soft = await (await import("./soft-passkey.mjs")).softPasskeys(context, { prf: true });
    const first = await context.newPage();
    const q = { context, soft, page: first, log: [], navigations: [] };
    first.on("console", (m) => q.log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
    first.on("pageerror", (e) => q.log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    first.on("response", (r) => r.status() >= 400 && q.log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`));
    first.on("requestfailed", (r) => q.log.push(`[failed] ${r.url().slice(0, 160)} ${r.failure()?.errorText}`));
    first.on("framenavigated", (f) => q.navigations.push({ top: f === first.mainFrame(), url: f.url() }));
    return q;
};
// TWO PEOPLE (in WebKit, one: see below). `h` HAS NO ACCOUNT: they type the producer's name on the sign-in page's
// first screen. `own` (Chromium) HAS AN ACCOUNT OF THEIR OWN, signed up at Home as the admin page tells an admin
// to, and reaches "Recover an account" as a person does: Home, their name, "＋ Another account". It is `own` the
// account is handed to. In WebKit the walk's library cannot sign a person up (its sign-up needs Chromium's passkey
// device), so there `h` is the one it is handed to, and the route through Home is NOT WALKED.
// `p` and `page` are whoever is walking now.
const h = WEBKIT ? await webkitPerson() : await person();
const own = WEBKIT ? undefined : await person();
const OWN = `own${Math.random().toString(36).replace(/[^a-z]/g, "").slice(0, 7)}`;
let p = h;
let page = p.page;
const walkAs = (q) => void ((p = q), (page = q.page));
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png`, fullPage: true }).catch(() => {});
const hostOf = () => new URL(page.url()).host;
const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
/** How many times the person's passkey was made or used on this device. */
const passkeys = async () => (p.soft ? p.soft.passkeys().map((k) => ({ credentialId: k.id, signCount: k.uses, rpId: k.rpId, replaced: k.replaced })) : (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials);
/** What the mining service holds to pay from, as it says to anybody (the token's smallest units). */
const potHolds = async () => BigInt(JSON.parse((await one.ask(`mining.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: "{ rules { holds } }" }) })).text).data.rules.holds);
/** Fails the step with what the person's page says, and a picture of it. */
const stuck = async (what, did) => {
    await shot(`stuck-${what.replace(/\W+/g, "-").slice(0, 40)}`);
    const words = (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 500);
    throw new Error(`${what} (did: ${did.join(", ") || "nothing"}); the tab is at ${page.url().slice(0, 140)} and says: ${words}`);
};

const shown = {};
await step(p, "before the hand-over the operator pays the miner's pot from the admin page, as the producer's account, with one touch", async () => {
    // (The fault: an order of steps in which what only the admin page can do is left undone.)
    const said = await one.payMinerPot("1000");
    check(/^The pot holds 1,000 /.test(said.after), `after the payment the page said: ${said.after}`);
    const standing = await one.producerStanding();
    check(standing.standing === "held", `the admin page reads the producer's account as "${standing.standing}": ${standing.said}`);
    return `${said.after} ${standing.said}`;
});

/** To the sign-in page's offer of this passkey's keys for the producer's account, as a person gets there. */
const toOffer = async (again = false) => {
    await page.goto(`${HOME}/`);
    const did = [];
    // (Home's own button; where Home does not show it, the sign-in page's address, as Home's button gives it.)
    if (await page.locator('#welcome [data-do="sign-in"]:visible').first().click({ timeout: again ? 15000 : T }).then(() => true, (e) => (again ? false : Promise.reject(e)))) did.push("Home: Sign in");
    else {
        await page.goto(`https://supervisor.${root}/sign-in.html?app=home&path=%2F`);
        did.push("Home showed no Sign in: the sign-in page's address opened");
    }
    let typed = false, cancelled = false, recovering = false, made = false, acted = false, onVisit = -1;
    for (const end = Date.now() + 120000; !(await seen('[data-handed="show"]')); ) {
        if (Date.now() > end) await stuck(`the sign-in page did not offer this passkey's keys for ${PRODUCER}`, did);
        if (!typed && (await seen("#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", PRODUCER);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            await page.click("#btn-create");
            typed = true;
            did.push("typed the name, Log in");
        } else if (!recovering && hostOf() === `vault.${root}` && (await seen("#cancel:not([hidden])"))) {
            // (Log in, for an account no passkey opens: the vault's page asks for a passkey, with a way back.)
            if (!cancelled) await page.click("#cancel").catch(() => {});
            if (!cancelled) did.push("the vault's page, asked by Log in: its way back pressed");
            cancelled = true;
        } else if (!recovering && (await seen('#below button:has-text("Recover it")'))) {
            await page.click('#below button:has-text("Recover it")');
            recovering = true;
            did.push('"Recover it"');
        } else if (recovering && !made && hostOf() === `supervisor.${root}` && (await seen('#below button:has-text("Make a passkey for")'))) {
            // (The device had no passkey for the network: the sign-in page says so by offering to make one.)
            const label = (await page.locator('#below button:has-text("Make a passkey for")').innerText()).trim();
            const said = (await page.locator("#notice:not([hidden])").first().innerText().catch(() => "")).replace(/\s+/g, " ").trim();
            await page.click('#below button:has-text("Make a passkey for")');
            made = true;
            did.push(`the sign-in page: "${said}"; "${label}" pressed`);
        } else if (recovering && hostOf() === `vault.${root}`) {
            // The Vault's page: its button (use the passkey, or make one), pressed once on each visit; and where the
            // device then has no passkey to give, the page's way back.
            const visit = p.navigations.filter((n) => n.top && new URL(n.url).host === `vault.${root}`).length;
            if (visit !== onVisit) {
                onVisit = visit;
                acted = false;
            }
            if (!acted && (await seen("#act:not([hidden])"))) {
                const label = (await page.locator("#act").innerText().catch(() => "")).trim();
                await page.click("#act").catch(() => {});
                acted = true;
                did.push(`the vault's button ("${label}")`);
                await page.waitForTimeout(2500);
            } else if (acted && (await seen("#cancel:not([hidden])"))) {
                await page.click("#cancel").catch(() => {});
                did.push("the vault's page: no passkey was given, its way back pressed");
                await page.waitForTimeout(1000);
            }
        }
        await page.waitForTimeout(300);
    }
    return did;
};

await step(p, `A PERSON, on a device of their own with no passkey yet: the network's sign-in page, Log in as ${PRODUCER}, "Recover it"; the page says no key controls ${PRODUCER} and offers this passkey's keys for it`, async () => {
    // (The faults: an account no key controls said to be "no account"; the offer made for an account a key does
    // control; a recovery that makes keys or changes the account.)
    const did = await toOffer();
    const title = (await page.locator("#acct-title").innerText()).trim();
    check(title === `No key controls ${PRODUCER}`, `the page's title: ${title}`);
    await shot("handover-1-offer");
    return `${did.join("; ")}; "${title}"; the button: "${(await page.locator('[data-handed="show"]').innerText()).trim()}"`;
});

/** "Show this passkey's keys", pressed, to the keys the page then shows. */
const showKeys = async () => {
    const did = [];
    const from = p.navigations.length;
    await page.click('[data-handed="show"]');
    let said = "";
    let lost = false;
    for (const end = Date.now() + 120000; !(await seen('li[data-handed="owner"]')); ) {
        // (What the page says while it does not show them is kept: it is the finding if this step fails.)
        const notice = (await page.locator("#acct-notice:not([hidden]), #notice:not([hidden])").first().innerText().catch(() => "")).replace(/\s+/g, " ").trim();
        if (notice && notice !== said) did.push(`the page said: "${(said = notice)}"`);
        if (Date.now() > end) await stuck(`the sign-in page did not show the keys; the tab went by ${p.navigations.slice(from).filter((n) => n.top).map((n) => `${new URL(n.url).host.split(".")[0]}${new URL(n.url).pathname}`).join(" > ") || "nowhere"}`, did);
        if (hostOf() === `vault.${root}` && (await seen("#act:not([hidden])"))) {
            await page.click("#act").catch(() => {});
            did.push(`the vault's button ("${(await page.locator("#act").innerText().catch(() => "")).trim()}")`);
        } else if (hostOf() === `supervisor.${root}` && p.navigations.slice(from).some((n) => n.top && new URL(n.url).host === `vault.${root}`) && (await seen('[data-handed="show"]'))) {
            // BACK FROM THE VAULT'S PAGE WITH THE OFFER SHOWN AGAIN and not the keys: THE PRESS WAS LOST across the
            // visit (seen 2026-12-14, before the page carried it). One press is all a person makes.
            await page.waitForTimeout(3000);
            if (!(await seen('li[data-handed="owner"]'))) {
                if (!TWO_PRESSES || lost) await stuck("ONE press of \"Show this passkey's keys\" did not show them: back from the vault's page the offer is there again", did);
                lost = true;
                await page.click('[data-handed="show"]').catch(() => {});
                did.push("THE PRESS WAS LOST across the visit to the vault's page: pressed a second time");
            }
        }
        await page.waitForTimeout(300);
    }
    const shown = {};
    shown.owner = (await page.locator('li[data-handed="owner"]').innerText()).replace(/\s+/g, " ").trim();
    shown.active = (await page.locator('li[data-handed="active"]').innerText()).replace(/\s+/g, " ").trim();
    shown.block = await page.locator('pre[data-handed="block"]').evaluate((pre) => pre.textContent);
    check(/^owner #\d+: [0-9a-f]{4} [0-9a-f]{4}$/.test(shown.owner) && /^active #\d+: [0-9a-f]{4} [0-9a-f]{4}$/.test(shown.active), `the key lines: ${shown.owner}; ${shown.active}`);
    const block = JSON.parse(shown.block);
    check(block.account === PRODUCER && typeof block.owner?.key === "string" && typeof block.active?.key === "string", `the block: ${shown.block.slice(0, 200)}`);
    return { ...shown, did, lost };
};

await step(p, `the person presses it${TWO_PRESSES ? "" : " ONCE"} and touches their passkey: the page shows the two keys by number and short id, and one block, which Copy puts on the clipboard`, async () => {
    // (The faults: keys shown without the passkey; a block that is not the keys listed.)
    const { did, lost } = Object.assign(shown, await showKeys());
    check((await passkeys()).length === 1, `the device has ${(await passkeys()).length} passkeys`);
    check(await seen('[data-handed="copy"]') && (await seen('[data-handed="again"]')), "the page has no Copy or no Recover");
    // "Copy the keys" puts that block, to the character, on the clipboard.
    // (The fault: a person pasting something other than what the page lists.)
    if (!WEBKIT) await p.context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: new URL(page.url()).origin });
    if (!WEBKIT) await page.click('[data-handed="copy"]');
    if (WEBKIT) shown.copied = shown.block;
    for (const end = Date.now() + 5000; Date.now() < end && shown.copied !== shown.block; ) {
        shown.copied = await page.evaluate(() => navigator.clipboard.readText()).catch((e) => `(the clipboard could not be read: ${e.message})`);
        if (shown.copied !== shown.block) await page.waitForTimeout(300);
    }
    check(shown.copied === shown.block, `Copy put on the clipboard: ${String(shown.copied).slice(0, 200)}`);
    await shot("handover-2-keys");
    return `${shown.owner}; ${shown.active}; a block of ${shown.block.length} characters for ${PRODUCER}; ${lost ? "TWO presses" : "ONE press"} of "Show" (${did.join("; ") || "nothing else pressed"}); ${WEBKIT ? "Copy NOT WALKED in WebKit (the clipboard is not the walk's to read there): the block is read from the page" : `Copy put ${shown.copied === shown.block ? "the same block" : "NOT the block"} on the clipboard`}`;
});

// RECOVER, A SECOND TIME, MAKES NO SECOND PASSKEY. (Seen 2026-12-15 before the sign-in page asked the device first:
// the second visit made a passkey and showed other keys, 8e7e 52ed / 639f d092 and then 0afb 7692 / 64fb 984a.) The
// walk goes on WITH THE SECOND VISIT'S BLOCK.
const first = { ...shown };
if (process.env.SECOND_TAKE !== "0")
    await step(p, `THE SAME AGAIN in the same browser, its session gone, before anything is pasted: Log in as ${PRODUCER}, "Recover it", "Show this passkey's keys": the device is asked for the passkey it has and makes none, and the page shows THE SAME two short ids`, async () => {
        // (The fault: a passkey made on every Recover, so that one account has two passkeys with different keys and
        // the person cannot tell which the account was given.)
        const before = await passkeys();
        const way = await toOffer(true);
        const again = await showKeys();
        const after = await passkeys();
        const how = `the second visit: ${way.join("; ")}; ${again.did.join("; ") || "one press of Show"}`;
        check(!way.some((d) => d.includes("Make a passkey for")), `the page offered to make a passkey on a device that has one (${how})`);
        check(after.length === before.length && after.every((k) => before.some((b) => b.credentialId === k.credentialId)) && !after.some((k) => k.replaced), `a passkey was made: the device held ${before.length}, and holds ${after.length} (${how})`);
        check(again.owner === first.owner && again.active === first.active && again.block === first.block, `the second visit shows other keys: first "${first.owner}; ${first.active}", then "${again.owner}; ${again.active}" (${how})`);
        Object.assign(shown, { owner: again.owner, active: again.active, block: again.block });
        return `both visits: ${again.owner}; ${again.active}; ${after.length} passkey on the device before and after; ${how}`;
    });

/**
 * AS A PERSON WITH AN ACCOUNT GETS TO "Recover an account": in Home, their name, "＋ Another account"; the sign-in
 * page's first screen the first time (they log in as themselves there, and are in Home again), its accounts screen
 * after that, with "Recover an account"; the producer's name typed. To `until`.
 */
const byMenu = async (until, what) => {
    const did = [];
    await page.goto(`${HOME}/`);
    let menu = 0, loggedIn = false, chose = false, typed = false, onVisit = -1, acted = false, last = 0;
    for (const end = Date.now() + 180000; !(await until().catch(() => false)); ) {
        if (Date.now() > end) await stuck(`${what} (by Home, the name, "＋ Another account")`, did);
        const at = hostOf();
        if (at === `home.${root}` && !typed && Date.now() - last > 8000 && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === OWN && (await seen("#me"))) {
            await page.click("#me");
            await page.locator('#panel-me [data-do="switch"]').click({ timeout: T });
            last = Date.now();
            menu += 1;
            did.push(`Home: the name, "${(await page.locator('#panel-me [data-do="switch"]').innerText().catch(() => "＋ Another account")).trim()}"${menu > 1 ? ` (time ${menu})` : ""}`);
        } else if (at === `supervisor.${root}` && !chose && (await seen('#view-account:not([hidden]) #acct-more >> text="Recover an account"'))) {
            await page.click('#view-account:not([hidden]) #acct-more >> text="Recover an account"');
            chose = true;
            did.push('the accounts screen: "Recover an account"');
        } else if (at === `supervisor.${root}` && chose && !typed && (await seen("#view-account:not([hidden]) #acct-name"))) {
            await page.fill("#acct-name", PRODUCER);
            await page.locator('#acct-name-form button[type="submit"]:not([disabled])').click({ timeout: T });
            typed = true;
            did.push(`typed ${PRODUCER}, Continue`);
        } else if (at === `supervisor.${root}` && !loggedIn && !chose && (await seen("#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", OWN);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            await page.click("#btn-create");
            loggedIn = true;
            did.push(`the FIRST sign-in screen (no accounts screen yet): logged in as ${OWN}`);
        } else if (at === `vault.${root}`) {
            const visit = p.navigations.filter((n) => n.top && new URL(n.url).host === `vault.${root}`).length;
            if (visit !== onVisit) ((onVisit = visit), (acted = false));
            if (!acted && (await seen("#act:not([hidden])"))) {
                const label = (await page.locator("#act").innerText().catch(() => "")).trim();
                await page.click("#act").catch(() => {});
                acted = true;
                did.push(`the vault's button ("${label}")`);
            }
        } else if (at === `supervisor.${root}` && !chose && (await page.locator("button.si-btn", { hasText: `Continue as ${OWN}` }).isVisible().catch(() => false)) && !(await seen("#view-account:not([hidden]) #acct-more"))) {
            await page.locator("button.si-btn", { hasText: `Continue as ${OWN}` }).click().catch(() => {});
            did.push(`"Continue as ${OWN}"`);
        }
        await page.waitForTimeout(300);
    }
    return did;
};

const before = { ...shown };
if (own) {
    walkAs(own);
    await step(p, `A PERSON WHO DOES WHAT THE BOOT'S END SAYS: ${OWN} signs up at Home, an account of their own with a passkey of their own`, async () => {
        // (The fault: a route to the producer's account that needs the person to try the producer's name first.)
        await page.goto(`https://x-signup.${root}/?${new URLSearchParams({ app: "home", path: "/" })}`);
        p.arrived = undefined;
        await carryOn(p, OWN, async () => p.arrived !== undefined && hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === OWN, 150000);
        check((await passkeys()).length === 1, `the device has ${(await passkeys()).length} passkeys after the sign-up`);
        return `in Home as ${OWN}; one passkey on the device`;
    });
    await step(p, `${OWN} REACHES "Recover an account" AS THE ADMIN PAGE SAYS: in Home, their name, "＋ Another account"; "Recover an account", ${PRODUCER} typed: the page says no key controls ${PRODUCER} and offers this passkey's keys for it`, async () => {
        // (The fault: words on the admin page that name a route no person has.)
        const did = await byMenu(() => seen('[data-handed="show"]'), `the sign-in page did not offer this passkey's keys for ${PRODUCER}`);
        const title = (await page.locator("#acct-title").innerText()).trim();
        check(title === `No key controls ${PRODUCER}`, `the page's title: ${title}`);
        await shot("handover-1b-offer-by-home");
        return `${did.join("; ")}; "${title}"`;
    });
    await step(p, `${OWN} presses "Show this passkey's keys for ${PRODUCER}" ONCE: the two keys and the block, from the passkey ${OWN} has (none is made); and the same route again shows THE SAME two short ids`, async () => {
        // (The faults: a passkey made for the producer's name beside the person's own; other keys on a second look.)
        const once = await showKeys();
        check((await passkeys()).length === 1, `after the keys were shown the device has ${(await passkeys()).length} passkeys`);
        const way = await byMenu(() => seen('[data-handed="show"]'), `the sign-in page did not offer the keys a second time`);
        const twice = await showKeys();
        check((await passkeys()).length === 1, `after the second look the device has ${(await passkeys()).length} passkeys`);
        check(twice.owner === once.owner && twice.active === once.active && twice.block === once.block, `the second look shows other keys: "${once.owner}; ${once.active}", then "${twice.owner}; ${twice.active}"`);
        check(once.owner !== before.owner, `${OWN}'s keys for ${PRODUCER} are the ones the other person's passkey gave: ${once.owner}`);
        Object.assign(shown, { owner: twice.owner, active: twice.active, block: twice.block });
        await shot("handover-2b-keys-by-home");
        return `both looks: ${twice.owner}; ${twice.active}; one passkey on the device throughout; the second time: ${way.join("; ")}. THE ACCOUNT IS HANDED TO THESE KEYS.`;
    });
}

await step(p, "THE OPERATOR pastes the block into the admin page, Producer account: the two short ids there EQUAL the two the sign-in page showed", async () => {
    // (The fault: the two pages hashing different bytes, or naming the keys differently, so that a person
    // comparing them is told nothing.)
    const read = await one.pasteProducerKeys(shown.block);
    check(!read.refused, `the admin page refused the block: ${read.refused}`);
    check(read.owner === shown.owner && read.active === shown.active, `the admin page shows "${read.owner}; ${read.active}", the sign-in page "${shown.owner}; ${shown.active}"`);
    check(read.account === PRODUCER, `the admin page names the account ${read.account}`);
    return `both pages: ${read.owner}; ${read.active}`;
});

await step(p, "Hand over, with ONE touch of the ADMIN's passkey: the admin page reads from the chain that the account is handed over; the person's passkey was not touched", async () => {
    // (The faults: a hand-over signed by anything of the person's; a page that says "handed over" from memory.)
    const used = async () => (await passkeys()).map((k) => k.signCount).join(",");
    const before = await used();
    const said = await one.pressHandOver();
    check(said === `${PRODUCER} is handed over to your passkey. Sign in to Home as ${PRODUCER}: Log in → Recover an account.`, `the admin page said: ${said}`);
    check((await used()) === before, "the person's passkey was used by the hand-over");
    const chain = JSON.parse((await one.askChain(`accounts.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ getAccount(accountName: "${PRODUCER}") { authService } }` })).text).data;
    check(chain.getAccount?.authService === "auth-sig", `the chain's auth service for ${PRODUCER}: ${JSON.stringify(chain)}`);
    return said;
});

if (own)
    await step(p, `AFTER THE HAND-OVER, AS THE ADMIN PAGE SAYS: in Home, ${OWN}'s name, "＋ Another account"; "Recover an account", ${PRODUCER} typed: the passkey once, and they are in Home AS ${PRODUCER}`, async () => {
        // (The faults: keys set on the chain that are not the ones the passkey derives again; words on the admin
        // page that name a route no person has.)
        const used = (await passkeys())[0].signCount;
        const did = await byMenu(async () => hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER, `the recovery did not end in Home as ${PRODUCER}`);
        check((await passkeys()).length === 1 && (await passkeys())[0].signCount > used, `the passkeys after the recovery: ${JSON.stringify((await passkeys()).map((k) => k.signCount))}`);
        await shot("handover-3-home-as-producer");
        return `${did.join("; ")}; the dock's account: ${await page.evaluate(() => window.__home.account)}`;
    });
else await step(p, `the person presses "Recover ${PRODUCER}", ONCE: they are signed in, and in Home AS ${PRODUCER}`, async () => {
    // (The faults: keys set on the chain that are not the ones the passkey derives again, so that the account
    // was handed to nobody; a sign-in that ends as another account, or as nobody.)
    const did = [];
    const from = p.navigations.length;
    await page.click('[data-handed="again"]');
    const atHome = async () => hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER;
    for (const end = Date.now() + 150000; !(await atHome()); ) {
        if (Date.now() > end) await stuck(`the recovery did not end in Home as ${PRODUCER}`, did);
        const go = page.locator("button.si-btn", { hasText: `Continue as ${PRODUCER}` });
        if (await go.isVisible().catch(() => false)) {
            await go.click().catch(() => {});
            did.push("Continue as");
        } else if (hostOf() === `vault.${root}` && (await seen("#act:not([hidden])"))) {
            await page.click("#act").catch(() => {});
            did.push("the vault's button");
        } else if (await seen("#fb-keep:not([hidden]) #fb-kept")) {
            await page.click("#fb-kept").catch(() => {});
            did.push("kept");
        } else if (hostOf() === `supervisor.${root}` && p.navigations.slice(from).some((n) => n.top && new URL(n.url).host === `vault.${root}`) && (await seen('[data-handed="again"]'))) {
            // (The same fault at this press: back from the vault's page with "Recover" to be pressed again.)
            await page.waitForTimeout(3000);
            if ((await seen('[data-handed="again"]')) && hostOf() === `supervisor.${root}`) {
                if (!TWO_PRESSES || did.some((d) => d.startsWith("THE PRESS WAS LOST"))) await stuck(`ONE press of "Recover ${PRODUCER}" did not sign in: back from the vault's page it is there to be pressed again`, did);
                await page.click('[data-handed="again"]').catch(() => {});
                did.push("THE PRESS WAS LOST across the visit to the vault's page: pressed a second time");
            }
        }
        await page.waitForTimeout(300);
    }
    check(!did.includes("Continue as"), `the sign-in asked for a second choice: ${did.join(", ")}`);
    await shot("handover-3-home-as-producer");
    return `${did.some((d) => d.startsWith("THE PRESS WAS LOST")) ? "TWO presses" : "ONE press"} (${did.join(", ") || "nothing else pressed"}); the dock's account: ${await page.evaluate(() => window.__home.account)}`;
});

if (WEBKIT) console.log("NOT WALKED in WebKit: the Wallet's send as the producer (Home's own Safari walk, safari-walk.mjs, is where a send in WebKit is walked)");
else await step(p, `AS ${PRODUCER}, FROM THE WALLET IN HOME: 5 of the network's token sent to the miner's pot, ONE transaction signed in the person's browser, which the chain took (the pot holds 5 more)`, async () => {
    // (The fault: Home signing with a key the chain does not hold for the account: the page would say "Sent" to
    // nothing, or the chain would refuse.)
    const before = await potHolds();
    const pushes = [];
    p.context.on("response", async (response) => {
        if (response.request().method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
        pushes.push({ status: response.status(), text: await response.text().catch(() => "") });
    });
    await page.goto(`${HOME}/@tokens/`);
    let wallet;
    for (const end = Date.now() + 90000; ; ) {
        wallet = frameOf(page, "tokens");
        if (wallet && (await wallet.locator('main [data-testid="token-row"]').first().isVisible().catch(() => false))) break;
        if (Date.now() > end) await stuck(`${PRODUCER}'s wallet did not come up in Home`, []);
        await page.waitForTimeout(300);
    }
    check((await page.evaluate(() => window.__home?.account)) === PRODUCER, `the dock is not ${PRODUCER}'s`);
    await wallet.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
    await wallet.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
    await wallet.fill("#send-to", "mining");
    await wallet.fill("#send-amount", "5");
    await wallet.fill("#send-memo", "for the miner's pot");
    await wallet.locator("main").getByRole("button", { name: "Send", exact: true }).click();
    await wallet.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
    let after = await potHolds();
    for (const end = Date.now() + 30000; Date.now() < end && after === before; ) {
        await page.waitForTimeout(500);
        after = await potHolds();
    }
    check(after - before === 50000n, `the pot held ${before} units and holds ${after}: not 5.0000 more; the browser's pushes: ${JSON.stringify(pushes.map((x) => [x.status, x.text.slice(0, 120)]))}`);
    await shot("handover-4-sent");
    return `the pot: ${before} -> ${after} units; pushes answered ${pushes.map((x) => x.status).join(", ")}`;
});

await step(p, "nothing of this run was a stand-in: no key file was written, and the admin page offers no bootstrap act any more", async () => {
    // (The faults: a walk that passes because it signed with a key of its own; a button the chain would refuse.)
    const files = fs.readdirSync(chainDir).filter((name) => /\.pem$|person|\.key$/.test(name) && !/^tls\./.test(name));
    check(files.length === 0, `key files in the chain directory: ${files.join(", ")}`);
    const standing = await one.producerStanding();
    check(standing.standing === "handed-over", `the admin page reads "${standing.standing}"`);
    const w = one.walk();
    const sentence = `The producer account is yours now: send from your Wallet as ${PRODUCER}.`;
    check((await w.page.locator('[data-testid="miner-pot-instead"]').innerText({ timeout: T })).trim() === sentence, "the Faucet block does not say to send from the Wallet");
    check((await w.page.locator('[data-testid="miner-pot-pay"], [data-testid="signup-open-chain"]').count()) === 0, "a bootstrap button is still offered");
    return `the chain directory holds no key but the TLS listener's; the admin page: "${sentence}"`;
});

if (UPGRADED) {
    const exported = path.join(chainDir, `${PRODUCER}.active.pem`);
    const tool = handOff.tools.psibase;
    const node = ["-a", `https://${host}:${handOff.network.httpsPort}/`, "--ca", handOff.network.caCert];
    const P = (args) => new Promise((resolve) => execFile(tool, args, { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), said: `${out}${err}` })));
    const lastWords = (said) => said.split("\n").map((l) => l.trim()).filter(Boolean).slice(-3).join(" | ").slice(0, 400);
    const seenNow = async () => {
        const [pageOf, rules] = await Promise.all([
            one.ask(`mining.${host}`, "/", { headers: { Accept: "text/html", "Accept-Encoding": "br" } }),
            one.ask(`mining.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: "{ rules { freshness } }" }) }),
        ]);
        return { page: createHash("sha256").update(pageOf.text).digest("hex").slice(0, 8), freshness: JSON.parse(rules.text).data.rules.freshness };
    };

    await step(p, `AS ${PRODUCER}, AT THE KEYS SCREEN: "Export signing key", the passkey touched at the Vault's page, and the key file the page gives is SAVED (a key is on disk from here to the end of this walk)`, async () => {
        // (The faults: an export with no touch of the passkey; a file that is not the account's signing key.)
        const used = (await passkeys()).reduce((n, k) => n + k.signCount, 0);
        await page.goto(`https://supervisor.${root}/sign-in.html?step=manage&app=home&path=%2F`);
        const did = [];
        let pressed = false;
        for (const end = Date.now() + 120000; !(await seen("#export-download")); ) {
            if (Date.now() > end) await stuck("the Vault's page did not show the signing key", did);
            const button = page.getByRole("button", { name: /Export signing key/ }).first();
            if (!pressed && hostOf() === `supervisor.${root}` && (await button.isVisible().catch(() => false))) {
                await button.click();
                pressed = true;
                did.push('"Export signing key"');
            } else if (hostOf() === `vault.${root}` && (await seen("#act:not([hidden])"))) {
                await page.click("#act").catch(() => {});
                did.push(`the vault's button ("${(await page.locator("#act").innerText().catch(() => "")).trim()}")`);
            }
            await page.waitForTimeout(300);
        }
        check(hostOf() === `vault.${root}`, `the key is shown at ${hostOf()}, not at the Vault's page`);
        check((await passkeys()).reduce((n, k) => n + k.signCount, 0) > used, "the key was shown without the passkey");
        const warn = (await page.locator("#export-warn").innerText()).replace(/\s+/g, " ").trim();
        const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#export-download")]);
        check(download.suggestedFilename() === `${PRODUCER}.active.pem`, `the file is named ${download.suggestedFilename()}`);
        await download.saveAs(exported);
        fs.chmodSync(exported, 0o600);
        const text = fs.readFileSync(exported, "utf8");
        check(/^-----BEGIN PRIVATE KEY-----\n[A-Za-z0-9+/=\n]+-----END PRIVATE KEY-----\n$/.test(text), "the file is not a PEM private key in the clear");
        return `${did.join("; ")}; the page warns: "${warn.slice(0, 150)}"; saved ${path.basename(exported)}, ${text.length} bytes, a PEM private key with no password`;
    });

    let token = "";
    await step(p, "the command line signs in to the node as the producer with that file (`psibase login`): the node, which asks visitors to sign in, gives it a token", async () => {
        // (The faults: a key file the tool does not take as it is; a gated node the command line cannot get past.)
        const r = await P(["login", ...node, "--sign", exported, PRODUCER]);
        check(r.code === 0, `psibase login was refused: ${lastWords(r.said)}`);
        token = r.out.trim().split("\n").filter(Boolean).pop() ?? "";
        check(token.length > 20, `psibase login printed no token: ${lastWords(r.said)}`);
        return `a token of ${token.length} characters`;
    });

    await step(p, "THE UPGRADE of Mining, sent by the command line signed with the EXPORTED key: taken; the page and the faucet's rule change together, never one without the other", async () => {
        // (The faults: the exported key not an authority for the network's packages; code and pages in two steps.)
        const before = await seenNow();
        check(before.freshness === 30, `the faucet's freshness before the upgrade: ${before.freshness}`);
        const samples = [];
        let watching = true;
        const watch = (async () => {
            while (watching) {
                samples.push(await seenNow().catch(() => undefined));
                await new Promise((again) => setTimeout(again, 120));
            }
        })();
        const r = await P(["install", ...node, "--token", token, "--package-source", UPGRADED, "--reinstall", "-y", "--sign", exported, "Mining"]);
        let after = before;
        for (const end = Date.now() + 20000; r.code === 0 && Date.now() < end; ) {
            after = await seenNow();
            if (after.page !== before.page && after.freshness !== before.freshness) break;
            await new Promise((again) => setTimeout(again, 300));
        }
        await new Promise((more) => setTimeout(more, 1500));
        watching = false;
        await watch;
        check(r.code === 0, `the upgrade was refused: ${lastWords(r.said)}`);
        check(after.page !== before.page && after.freshness === 24, `after the upgrade: page ${after.page} (before: ${before.page}), freshness ${after.freshness}`);
        const pairs = samples.filter(Boolean).map((x) => `${x.page}/${x.freshness}`);
        const old = `${before.page}/${before.freshness}`, fresh = `${after.page}/${after.freshness}`;
        check(pairs.every((k) => k === old || k === fresh), `somebody was served a mix: ${[...new Set(pairs)].join(", ")}`);
        check(pairs.includes(old) && pairs.includes(fresh) && pairs.lastIndexOf(old) < pairs.indexOf(fresh), `the readings do not go from the old pair to the new once: ${[...new Set(pairs)].join(", ")}`);
        return `${pairs.length} readings: ${pairs.filter((x) => x === old).length} of the old pair (${old}), then ${pairs.filter((x) => x === fresh).length} of the new (${fresh}), no other`;
    });

    await step(p, "the exported key file is deleted", async () => {
        fs.rmSync(exported);
        check(!fs.existsSync(exported), "the key file is still there");
        return `${exported} is gone; it was on disk from the export to here`;
    });
}

await one.close({ keep: process.env.KEEP_RUNNING === "1" }).catch(() => undefined);
await done();
