// THE HAND-OVER OF THE PRODUCER'S ACCOUNT, BOTH HALVES, end to end: on a chain made by the admin page's Create (the
// Production set, a node with no test flag), the operator opens sign-up and pays the miner's pot while the node
// still holds the producer's account; then presses "Take the producer account with your passkey" on the admin page.
// THE SAME TAB goes to the network's sign-in page, which the node tells that the request is its admin page's; the
// operator's passkey gives its public keys for the account at the Vault's page; a button brings the tab back to
// the admin page with them; the admin page shows their short ids and hands the account over with one touch; and
// the operator signs in to Home AS THE PRODUCER'S ACCOUNT, from whose Wallet they then pay the miner's pot.
// Nothing is copied or pasted on that path. The paste field is still there and still works (one step).
//
// What a link that is not the admin page's gets, at both ends, is walked too: an entry link anybody wrote, a
// return taken twice or carrying another value.
//
// No key is made by this walk and none is written anywhere: the keys are the ones the (virtual) passkey derives
// in the Vault's page; the admin page is given public keys only.
//
//   node production-handover.mjs <build-dir> <https-port> <chain-dir>
//   PSIBASE_HOST, PSIBASE_CA   as production-walk.mjs (part 1, which this runs first, in this process)
//   EXPORT_UPGRADE=<dir>       then, as the producer in their own browser: "Export signing key" at the keys
//                              screen, the key file the Vault's page gives SAVED TO DISK, and with it and the
//                              command line an upgrade of Mining from <dir> (index.json and a Mining.psi whose
//                              page says "(Upgraded.)" and whose faucet rule `freshness` is 24). THE EXPORTED
//                              KEY IS ON DISK DURING THAT RUN; the walk deletes it at its end.
// Run from a directory that holds node_modules/playwright-core, part 1 as production-walk-node.mjs, Home's
// e2e/lib.mjs and apps.txt, as tools/landing/production-walk.sh lays them out.
//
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
const { person, step, check, frameOf, root, HOME, T, shots, done } = await import("./lib.mjs");

const PRODUCER = handOff.chain.producer;
const host = handOff.network.host;
// THE OPERATOR'S OWN BROWSER (part 1's: the admin page's tab, its passkey device) is where the account is taken:
// the admin page sends that tab to the sign-in page and gets it back. `p` is that tab, in the shape Home's walks
// give a person. `v` is A VISITOR, in another browser, with nothing of the operator's: whoever follows a link.
const W = one.walk();
const p = { page: W.page, context: W.context, cdp: W.cdp, authenticatorId: W.authenticatorId, log: [], navigations: [] };
W.page.on("framenavigated", (f) => p.navigations.push({ top: f === W.page.mainFrame(), url: f.url() }));
W.page.on("console", (m) => p.log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
W.page.on("response", (r) => r.status() >= 400 && p.log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`));
const { page } = p;
const v = await person();
const shot = (name, of = page) => of.screenshot({ path: `${shots}/${name}.png`, fullPage: true }).catch(() => {});
const hostOf = (of = page) => new URL(of.url()).host;
const seen = (selector, of = page) => of.locator(selector).first().isVisible().catch(() => false);
/** The passkeys of the operator's device: how many, and how often each was used. */
const passkeys = async () => (W.soft ? W.soft.passkeys().map((k) => ({ credentialId: k.id, signCount: k.uses, rpId: k.rpId })) : (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials);
/** The passkeys the device held before the account was taken: the admin page's own. */
const heldBefore = new Set((await passkeys()).map((k) => k.credentialId));
/** What the mining service holds to pay from, as it says to anybody (the token's smallest units). */
const potHolds = async () => BigInt(JSON.parse((await one.ask(`mining.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: "{ rules { holds } }" }) })).text).data.rules.holds);
/** Fails the step with what the page says, and a picture of it. */
const stuck = async (what, did, of = page) => {
    await shot(`stuck-${what.replace(/\W+/g, "-").slice(0, 40)}`, of);
    const words = (await of.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 500);
    throw new Error(`${what} (did: ${did.join(", ") || "nothing"}); the tab is at ${of.url().slice(0, 140)} and says: ${words}`);
};
const ADMIN = `https://x-admin.${root}`;
const SIGN_IN = `https://supervisor.${root}/sign-in.html`;
const NOT_FROM_ADMIN = "This request did not come from this node's admin page.";
const NOT_ASKED_HERE = "This link did not come from a request made on this page.";
/** What the sign-in page says in its notice. */
const noticeOf = async (of) => (await of.locator("#acct-notice:not([hidden]), #mg-notice:not([hidden]), #notice:not([hidden])").first().innerText().catch(() => "")).replace(/\s+/g, " ").trim();
/** An entry link as the admin page writes one. */
const entry = (change = {}) => `${SIGN_IN}?${new URLSearchParams({ handover: PRODUCER, return: `${ADMIN}/`, state: createHash("sha256").update(`made up ${Math.random()}`).digest("base64url"), ...change })}`;
/** The sign-in page, having been given an entry link, is its ordinary self with the one line, and offers nothing. */
const refusedEntry = async (of, how) => {
    const end = Date.now() + T;
    while ((await noticeOf(of)) !== NOT_FROM_ADMIN) {
        if (Date.now() > end) await stuck(`${how}: the sign-in page did not say that the request is not the admin page's`, [`its notice: "${await noticeOf(of)}"`], of);
        await of.waitForTimeout(200);
    }
    check(!(await seen("[data-handed]", of)), `${how}: the page offers the keys' step`);
    const at = new URL(of.url());
    check(at.host === `supervisor.${root}` && !["handover", "return", "state"].some((name) => at.searchParams.has(name)), `${how}: the address still carries the request: ${of.url()}`);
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

await step(v, `A LINK ANYBODY CAN WRITE: the sign-in page given "${PRODUCER}", this node's admin page as the return and a made-up value says "${NOT_FROM_ADMIN}" and offers nothing: typed cold, followed from another app of this network, and from a page of no site`, async () => {
    // (The faults: the keys' step offered on a link's word, to a visitor the admin page never sent; the request
    // left in the address, to be taken again by a reload.)
    await v.page.goto(entry());
    await refusedEntry(v.page, "typed cold");
    await v.page.goto(`${HOME}/`);
    await v.page.waitForLoadState("domcontentloaded");
    const from = hostOf(v.page);
    await v.page.evaluate((to) => window.location.assign(to), entry());
    await v.page.waitForURL((url) => url.host === `supervisor.${root}`, { timeout: T });
    await refusedEntry(v.page, `followed from ${from}`);
    await v.page.goto("about:blank");
    await v.page.evaluate((to) => window.location.assign(to), entry());
    await v.page.waitForURL((url) => url.host === `supervisor.${root}`, { timeout: T });
    await refusedEntry(v.page, "followed from a page of no site");
    return `typed cold; followed from ${from}; followed from about:blank`;
});

await step(v, "A LINK THAT IS NOT WHOLE AND EXACT is the same to the page: another network's admin page, the admin page's name as a user name, another path of the admin page, http, a value too long or with other characters, a name that is no account's", async () => {
    // (The fault: a return address, or a value, that is nearly right taken for right.)
    const links = {
        "another network's admin page": { return: "https://x-admin.other.example/" },
        "the admin page's name as a user name": { return: `https://x-admin.${root}@evil.example/` },
        "another path": { return: `${ADMIN}/configuration` },
        "a fragment of its own": { return: `${ADMIN}/#keys=x` },
        http: { return: `http://x-admin.${root}/` },
        "a value too long": { state: "a".repeat(65) },
        "a value with other characters": { state: "abcdefghijklmnop&keys=x" },
        "a name that is no account's": { handover: "Not A Name" },
    };
    for (const [how, change] of Object.entries(links)) {
        await v.page.goto(entry(change));
        await refusedEntry(v.page, how);
    }
    return Object.keys(links).join("; ");
});

/**
 * THE OPERATOR PRESSES "Take the producer account with your passkey" on the admin page, and goes through the sign-in
 * page to its keys. Returns what was pressed, with the entry link the admin page sent the tab to.
 */
const takeToKeys = async (where) => {
    const did = [];
    const from = p.navigations.length;
    await page.click(where);
    did.push('"Take the producer account with your passkey"');
    let pressed = false, begun = false, made = false, acted = false, onVisit = -1;
    for (const end = Date.now() + 180000; !(await seen('li[data-handed="owner"]')); ) {
        if (Date.now() > end) await stuck(`the sign-in page did not show the keys; the tab went by ${p.navigations.slice(from).filter((n) => n.top).map((n) => `${new URL(n.url).host.split(".")[0]}${new URL(n.url).pathname}`).join(" > ") || "nowhere"}; its notice: "${await noticeOf(page)}"`, did);
        if (!begun && hostOf() === `supervisor.${root}` && (await seen('#below button:has-text("Continue with your passkey")'))) {
            // (No passkey of the network's in this browser yet: the sign-in page says who asked and waits for a press.)
            shown.first = await noticeOf(page);
            await shot("handover-0-sign-in-arrival");
            await page.click('#below button:has-text("Continue with your passkey")');
            begun = true;
            did.push('"Continue with your passkey"');
        } else if (!pressed && hostOf() === `supervisor.${root}` && (await seen('[data-handed="show"]'))) {
            shown.asked = (await page.locator('[data-handed="asked"]').first().innerText().catch(() => "")).trim();
            shown.offerAt = page.url();
            await shot("handover-1-sign-in-offer");
            await page.click('[data-handed="show"]');
            pressed = true;
            did.push(`"${`Show this passkey's keys for ${PRODUCER}`}", once`);
        } else if (!made && hostOf() === `supervisor.${root}` && (await seen('#below button:has-text("Make a passkey for")'))) {
            // (The device had no passkey for the network: the sign-in page says so by offering to make one.)
            shown.make = (await page.locator('#below button:has-text("Make a passkey for")').innerText()).trim();
            await page.click('#below button:has-text("Make a passkey for")');
            made = true;
            did.push(`"${shown.make}"`);
        } else if (hostOf() === `vault.${root}`) {
            // The Vault's page: its button (use the passkey, or make one), pressed once on each visit; and where
            // the device has no passkey for the network, the page's way back.
            const visit = p.navigations.filter((n) => n.top).length;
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
            } else if (await seen("#cancel:not([hidden])")) {
                await page.click("#cancel").catch(() => {});
                did.push("the vault's page: no passkey here, back");
                await page.waitForTimeout(1000);
            }
        }
        await page.waitForTimeout(300);
    }
    const entered = p.navigations.slice(from).find((n) => n.top && new URL(n.url).host === `supervisor.${root}` && new URL(n.url).searchParams.has("handover"));
    return { did, entered: entered?.url };
};
/** The confirmation the admin page shows for keys it holds: the account, and the two short ids it worked out. */
const confirmation = async () => {
    const line = async (which) => (await page.locator(`[data-testid="producer-key-${which}"]`).innerText()).replace(/\s+/g, " ").trim();
    return { owner: await line("owner"), active: await line("active"), account: (await page.locator('[data-testid="producer-keys-read"] b').first().innerText()).trim() };
};

let first;
await step(p, `THE OPERATOR presses "Take the producer account with your passkey" on the admin page: the SAME TAB is at the sign-in page, which says once who asked and offers this passkey's keys for ${PRODUCER}; one press and a touch of the passkey at the Vault's page, and the two keys are shown by number and short id, with a button back to the admin page`, async () => {
    // (The faults: a request the node was not told of, so that the sign-in page refuses its own admin page; the
    // request left in the address; keys shown without the passkey; a return that goes by itself.)
    one.letSignInThrough();
    await one.producerStanding();
    check(await seen('[data-testid="producer-account"] [data-testid="producer-take"]'), "the admin page's Producer account has no button to take it");
    check(await seen('[data-testid="producer-keys"]'), "the paste field is gone");
    first = await takeToKeys('[data-testid="producer-account"] [data-testid="producer-take"]');
    check(first.entered, "the tab was never at the sign-in page with a request");
    const asked = new URL(first.entered);
    check(asked.searchParams.get("handover") === PRODUCER && asked.searchParams.get("return") === `${ADMIN}/` && /^[A-Za-z0-9_-]{43}$/.test(asked.searchParams.get("state") ?? ""), `the entry link: ${first.entered}`);
    check(shown.asked === `The node's admin page asked for ${PRODUCER}'s public keys`, `the sign-in page said who asked: "${shown.asked}"`);
    check(!["handover", "return", "state"].some((name) => new URL(shown.offerAt).searchParams.has(name)), `the offer's address still carries the request: ${shown.offerAt}`);
    shown.owner = (await page.locator('li[data-handed="owner"]').innerText()).replace(/\s+/g, " ").trim();
    shown.active = (await page.locator('li[data-handed="active"]').innerText()).replace(/\s+/g, " ").trim();
    shown.block = await page.locator('pre[data-handed="block"]').evaluate((pre) => pre.textContent);
    check(/^owner #\d+: [0-9a-f]{4} [0-9a-f]{4}$/.test(shown.owner) && /^active #\d+: [0-9a-f]{4} [0-9a-f]{4}$/.test(shown.active), `the key lines: ${shown.owner}; ${shown.active}`);
    check(JSON.parse(shown.block).account === PRODUCER, `the block: ${shown.block.slice(0, 200)}`);
    const back = (await page.locator('[data-handed="return"]').innerText()).trim();
    check(back === `Return to x-admin.${root}`, `the button back reads "${back}"`);
    // NOTHING RETURNS BY ITSELF: the page stays where it is until the person presses.
    await page.waitForTimeout(3000);
    check(hostOf() === `supervisor.${root}` && (await seen('[data-handed="return"]')), `without a press the tab is at ${page.url().slice(0, 100)}`);
    await shot("handover-2-sign-in-keys");
    return `${first.did.join("; ")}; "${shown.asked}"; ${shown.owner}; ${shown.active}; "${back}"; 3 s later the tab is still at the sign-in page`;
});

let returned, second;
await step(p, `the operator presses "Return to x-admin.${root}": the admin page shows ${PRODUCER} and the two short ids, which it worked out itself from the keys and which EQUAL the sign-in page's; the address bar holds no key and no value; nothing has been sent to the chain`, async () => {
    // (The faults: short ids read from the link and not from the keys; the keys left in the address and the
    // history; the hand-over sent on the return, without the admin's press.)
    const from = p.navigations.length;
    const touched = { ...W.touched };
    await page.click('[data-handed="return"]');
    await page.waitForSelector('[data-testid="producer-account"][data-returned="keys"] [data-testid="producer-keys-read"]', { timeout: T });
    returned = p.navigations.slice(from).find((n) => n.top && new URL(n.url).host === `x-admin.${root}` && n.url.includes("#keys="))?.url;
    check(returned, "the tab did not come back to the admin page with the keys");
    const at = new URL(returned);
    check(`${at.origin}${at.pathname}${at.search}` === `${ADMIN}/`, `the return went to ${returned.slice(0, 120)}`);
    check(new URLSearchParams(at.hash.slice(1)).get("keys") === shown.block, "the keys that came back are not the block the sign-in page showed");
    check(page.url() === `${ADMIN}/#/configuration`, `the address bar: ${page.url().slice(0, 160)}`);
    const read = await confirmation();
    check(read.owner === shown.owner && read.active === shown.active && read.account === PRODUCER, `the admin page shows "${read.account}: ${read.owner}; ${read.active}", the sign-in page "${shown.owner}; ${shown.active}"`);
    check(W.touched.get === touched.get && W.touched.create === touched.create, "a passkey was asked for on the return");
    const standing = await one.producerStanding();
    check(standing.standing === "held", `the account is "${standing.standing}" before any press of Hand over`);
    await shot("handover-3-admin-confirmation");
    return `both pages: ${read.owner}; ${read.active}; the address bar: ${page.url()}; the account is still held by the node`;
});

/** The passkeys this device holds for the network (the Vault's), not the admin page's own. */
const networkPasskeys = async () => (await passkeys()).filter((k) => !heldBefore.has(k.credentialId));

await step(p, `TAKEN A SECOND TIME in the same browser, before anything is handed over: the device is asked for the passkey it has and makes none; the sign-in page shows THE SAME two short ids, and the admin page the same again`, async () => {
    // (THE FAULT: a passkey made on every visit. The person who repeats the step would hand over the keys of one
    // visit and sign in with the passkey of the other: the account handed to keys nobody can use again.)
    const before = await networkPasskeys();
    check(before.length === 1, `after the first visit the device holds ${before.length} passkeys for the network`);
    const again = await takeToKeys('[data-testid="producer-account"] [data-testid="producer-take"]');
    check(again.entered && new URL(again.entered).searchParams.get("state") !== new URL(first.entered).searchParams.get("state"), "the second request carries the first one's value");
    const owner = (await page.locator('li[data-handed="owner"]').innerText()).replace(/\s+/g, " ").trim();
    const active = (await page.locator('li[data-handed="active"]').innerText()).replace(/\s+/g, " ").trim();
    const after = await networkPasskeys();
    check(after.length === 1, `the second visit left the device with ${after.length} passkeys for the network: one was made`);
    check(owner === shown.owner && active === shown.active, `the second visit shows "${owner}; ${active}", the first "${shown.owner}; ${shown.active}"`);
    await page.click('[data-handed="return"]');
    await page.waitForSelector('[data-testid="producer-account"][data-returned="keys"] [data-testid="producer-keys-read"]', { timeout: T });
    const read = await confirmation();
    check(read.owner === shown.owner && read.active === shown.active, `after the second return the admin page shows "${read.owner}; ${read.active}"`);
    second = again.entered;
    return `${again.did.join("; ")}; one passkey for the network before and after; both visits: ${owner}; ${active}`;
});

await step(p, "THE PASTE FIELD still takes the block, as in a browser where the tab cannot be sent: emptied, the confirmation goes; the block pasted, it shows the same two short ids", async () => {
    // (The fault: the paste path lost with the new one.)
    await page.fill('[data-testid="producer-keys"]', "");
    await page.waitForSelector('[data-testid="producer-keys-read"]', { state: "detached", timeout: T });
    const read = await one.pasteProducerKeys(shown.block);
    check(!read.refused, `the admin page refused the block: ${read.refused}`);
    check(read.owner === shown.owner && read.active === shown.active && read.account === PRODUCER, `pasted, the admin page shows "${read.owner}; ${read.active}"`);
    return `emptied: no confirmation; pasted: ${read.owner}; ${read.active}`;
});

await step(p, `Hand over, with ONE touch of the ADMIN's passkey: the admin page reads from the chain that ${PRODUCER} is handed over`, async () => {
    // (The faults: a hand-over signed by anything but the admin's touch; "handed over" said from memory.)
    const said = await one.pressHandOver();
    check(said === `${PRODUCER} is handed over to your passkey. Sign in to Home as ${PRODUCER}: Log in → Recover an account.`, `the admin page said: ${said}`);
    const chain = JSON.parse((await one.askChain(`accounts.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ getAccount(accountName: "${PRODUCER}") { authService } }` })).text).data;
    check(chain.getAccount?.authService === "auth-sig", `the chain's auth service for ${PRODUCER}: ${JSON.stringify(chain)}`);
    return said;
});

await step(p, `A RETURN IS TAKEN ONCE, AND ONLY THIS TAB'S OWN: the same link again, and a link with another value, each show "${NOT_ASKED_HERE}" and no keys; the entry link that began it now gets the sign-in page's "${NOT_FROM_ADMIN}"`, async () => {
    // (The faults: a return replayed; a link somebody else wrote taken for the admin's own; an entry link good a
    // second time after its return was taken.)
    const refused = async (link, how) => {
        await page.goto("about:blank");
        await page.goto(link);
        await page.waitForSelector('[data-testid="producer-account"]', { timeout: T });
        const said = (await page.locator('[data-testid="producer-return-refused"]').innerText({ timeout: T }).catch(() => "")).trim();
        check(said === NOT_ASKED_HERE, `${how}: the admin page said "${said}"`);
        check(!(await seen('[data-testid="producer-keys-read"]')), `${how}: keys are shown`);
        check(page.url() === `${ADMIN}/#/configuration`, `${how}: the address bar: ${page.url().slice(0, 160)}`);
    };
    await refused(returned, "the same return a second time");
    await refused(`${ADMIN}/#keys=${encodeURIComponent(shown.block)}&state=${"A".repeat(43)}`, "a return with another value");
    await refused(`${ADMIN}/#keys=${encodeURIComponent(shown.block)}`, "a return with no value");
    for (const link of [first.entered, second]) {
        await v.page.goto(link);
        await refusedEntry(v.page, "an entry link, after its return was taken");
    }
    return "the same return again; another value; no value; the entry link again, in another browser";
});

await step(p, `in the same browser the operator signs in to Home: Log in as ${PRODUCER}, the passkey: they are in Home AS ${PRODUCER}`, async () => {
    // (The faults: keys set on the chain that are not the ones the passkey derives again, so that the account
    // was handed to nobody; a sign-in that ends as another account, or as nobody.)
    const did = [];
    await page.goto(`${HOME}/`);
    const atHome = async () => hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER;
    let typed = false, started = false;
    for (const end = Date.now() + 180000; !(await atHome()); ) {
        if (Date.now() > end) await stuck(`the sign-in did not end in Home as ${PRODUCER}; the sign-in page's notice: "${await noticeOf(page)}"`, did);
        const once = async (what, selector) => {
            if (did.includes(what) || !(await seen(selector))) return false;
            await page.locator(selector).first().click().catch(() => {});
            did.push(what);
            return true;
        };
        if (!started && hostOf() === `home.${root}` && (await seen('#welcome [data-do="sign-in"]:visible'))) {
            await page.locator('#welcome [data-do="sign-in"]:visible').first().click().catch(() => {});
            started = true;
            did.push("Sign in");
        } else if (!typed && (await seen("#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", PRODUCER);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            await page.click("#btn-create");
            typed = true;
            did.push("typed the name, Log in");
        } else if (hostOf() === `vault.${root}` && (await seen("#act:not([hidden])"))) {
            await page.click("#act").catch(() => {});
            if (!did.includes("the vault's button")) did.push("the vault's button");
        } else if (await once('"Recover it"', '#below button:has-text("Recover it")')) {
        } else if (await once(`"Recover ${PRODUCER}"`, '[data-handed="again"]')) {
        } else if (await once("Continue as", `button.si-btn:has-text("Continue as ${PRODUCER}")`)) {
        } else if (await seen("#fb-keep:not([hidden]) #fb-kept")) {
            await page.click("#fb-kept").catch(() => {});
            if (!did.includes("kept")) did.push("kept");
        }
        await page.waitForTimeout(300);
    }
    await shot("handover-4-home-as-producer");
    return `${did.join(", ")}; the dock's account: ${await page.evaluate(() => window.__home.account)}`;
});

await step(p, `SIGNED IN, and sent links: one nobody registered leaves the person signed in and in their app, as any visit to the sign-in page does; one the admin page DID register, for ${PRODUCER} which a key now controls, offers nothing`, async () => {
    // (The faults: a junk link that leaves a signed-in person on a first screen that does nothing; the keys' step
    // offered, or a recovery begun, for an account a key controls because a request for it is out.)
    const inHome = async (how) => {
        const end = Date.now() + T;
        while (!(hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER)) {
            check(!(await seen('[data-handed], #below button:has-text("Continue with your passkey"), #below button:has-text("Make a passkey for")')), `${how}: the sign-in page offers the keys' step`);
            if (Date.now() > end) await stuck(`${how}: the person did not end in Home as ${PRODUCER}`, [`the sign-in page's notice: "${await noticeOf(page)}"`]);
            await page.waitForTimeout(300);
        }
    };
    await page.goto(entry({ app: "home", path: "/" }));
    await inHome("a link nobody registered");
    // (The sign-in page stops an app that sends a person back to it within seconds; the walk is not that.)
    await page.waitForTimeout(35000);
    // The admin's own session registers a pair for the account that is handed over.
    await page.goto(`${ADMIN}/#/dashboard`);
    await page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
    const state = createHash("sha256").update(`registered ${Math.random()}`).digest("base64url");
    const begun = await page.evaluate(async (body) => (await fetch("/handover/begin", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).status, { account: PRODUCER, state });
    check(begun === 204, `the node answered ${begun} to the admin's request`);
    await page.goto(entry({ state, app: "home", path: "/" }));
    await inHome(`a registered request for ${PRODUCER}, which a key controls`);
    return `both end in Home as ${PRODUCER}, with nothing offered on the way`;
});

await step(v, `IN ANOTHER BROWSER PROFILE THAT HOLDS ONLY THE PASSKEY (nothing this browser remembers): Log in as ${PRODUCER} with it ends in Home AS ${PRODUCER}`, async () => {
    // (THE FAULT: an account handed to keys that only this browser's memory can find again: the passkey alone,
    // on a device that has never been here, must be enough.)
    if (W.soft) return "NOT WALKED in WebKit: the software passkey is one browser context's and gives its passkeys to no other";
    const mine = await networkPasskeys();
    check(mine.length === 1, `the operator's device holds ${mine.length} passkeys for the network`);
    const cold = await person();
    await cold.cdp.send("WebAuthn.addCredential", { authenticatorId: cold.authenticatorId, credential: mine[0] });
    const did = [];
    await cold.page.goto(`${HOME}/`);
    const atHome = async () => hostOf(cold.page) === `home.${root}` && (await cold.page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER;
    let typed = false, started = false;
    for (const end = Date.now() + 180000; !(await atHome()); ) {
        if (Date.now() > end) await stuck(`with the passkey alone the sign-in did not end in Home as ${PRODUCER}; the sign-in page's notice: "${await noticeOf(cold.page)}"`, did, cold.page);
        if (!started && hostOf(cold.page) === `home.${root}` && (await seen('#welcome [data-do="sign-in"]:visible', cold.page))) {
            await cold.page.locator('#welcome [data-do="sign-in"]:visible').first().click().catch(() => {});
            started = true;
            did.push("Sign in");
        } else if (!typed && (await seen("#view-welcome:not([hidden]) #start-name", cold.page))) {
            await cold.page.fill("#start-name", PRODUCER);
            await cold.page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            await cold.page.click("#btn-create");
            typed = true;
            did.push("typed the name, Log in");
        } else if (hostOf(cold.page) === `vault.${root}` && (await seen("#act:not([hidden])", cold.page))) {
            await cold.page.click("#act").catch(() => {});
            if (!did.includes("the vault's button")) did.push("the vault's button");
        } else if (await seen("#fb-keep:not([hidden]) #fb-kept", cold.page)) {
            await cold.page.click("#fb-kept").catch(() => {});
            if (!did.includes("kept")) did.push("kept");
        }
        await cold.page.waitForTimeout(300);
    }
    await cold.context.close().catch(() => {});
    return `${did.join(", ")}; the dock's account there: ${PRODUCER}`;
});

await step(p, `AS ${PRODUCER}, FROM THE WALLET IN HOME: 5 of the network's token sent to the miner's pot, ONE transaction signed in the person's browser, which the chain took (the pot holds 5 more)`, async () => {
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
        const used = (await passkeys())[0].signCount;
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
        check((await passkeys())[0].signCount > used, "the key was shown without the passkey");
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

await step(p, `AT THE END, still signed in: a link nobody registered, to the sign-in page itself, shows the person's own page with the one line "${NOT_FROM_ADMIN}", and "Sign out of this browser" on it signs them out`, async () => {
    // (The fault: a refused link that leaves the sign-in page half started, where its own buttons do nothing.)
    await page.goto(entry());
    await refusedEntry(page, "signed in, a link nobody registered");
    const said = (await page.locator("section, main").first().innerText()).replace(/\s+/g, " ").trim();
    check(await seen("#btn-forget:not([hidden])"), `the page does not offer to sign out; it says: ${said.slice(0, 300)}`);
    await page.click("#btn-forget");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T }).catch(() => stuck("pressing Sign out did not end at the sign-in page's first screen", []));
    check(!(await seen("#btn-forget:not([hidden])")), "the page still offers to sign out");
    await page.goto(`${HOME}/`);
    await page.waitForTimeout(3000);
    const as = await page.evaluate(() => window.__home?.account).catch(() => undefined);
    check(as !== PRODUCER, `Home still acts as ${PRODUCER} after the sign-out`);
    return `the line shown on the person's own page; signed out, and Home no longer acts as ${PRODUCER}`;
});

await one.close({ keep: process.env.KEEP_RUNNING === "1" }).catch(() => undefined);
await done();
