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
    check(!(await seen("[data-handed], #view-handover:not([hidden])", of)), `${how}: the page offers the keys' step`);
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

/** The passkeys this device holds for the network (the Vault's), not the admin page's own. */
const networkPasskeys = async () => (await passkeys()).filter((k) => !heldBefore.has(k.credentialId));
/** The confirmation the admin page shows for keys it holds: the account, and the two short ids it worked out. */
const confirmation = async () => {
    const line = async (which) => (await page.locator(`[data-testid="producer-key-${which}"]`).innerText()).replace(/\s+/g, " ").trim();
    return { owner: await line("owner"), active: await line("active"), account: (await page.locator('[data-testid="producer-keys-read"] b').first().innerText()).trim() };
};
const TAKE = '[data-testid="producer-account"] [data-testid="producer-take"]';
// A MAKING THAT THE PERSON CLOSES (the device's own sheet, cancelled): the Vault's page is answered as a browser
// answers it then, NotAllowedError, for ONE making that the walk names (`closing.next`). Chromium only.
const closing = { next: false, used: false, nextGet: false, usedGet: false };
if (!W.soft) {
    await p.context.exposeBinding("__walkCloseMaking", () => {
        if (!closing.next) return false;
        closing.next = false;
        closing.used = true;
        return true;
    });
    // (And one USE of a passkey, closed the same way.)
    await p.context.exposeBinding("__walkCloseUse", () => {
        if (!closing.nextGet) return false;
        closing.nextGet = false;
        closing.usedGet = true;
        return true;
    });
    await p.context.addInitScript(() => {
        if (!window.location.host.startsWith("vault.") || !navigator.credentials) return;
        const real = navigator.credentials.create.bind(navigator.credentials);
        navigator.credentials.create = async (options) => {
            if (await window.__walkCloseMaking()) throw new DOMException("The operation either timed out or was not allowed.", "NotAllowedError");
            return real(options);
        };
        const realGet = navigator.credentials.get.bind(navigator.credentials);
        navigator.credentials.get = async (options) => {
            if (options?.publicKey && (await window.__walkCloseUse())) throw new DOMException("The operation either timed out or was not allowed.", "NotAllowedError");
            return realGet(options);
        };
    });
}
const BACK_WITH_KEYS = '[data-testid="producer-account"][data-returned="keys"] [data-testid="producer-keys-read"]';
/**
 * THE OPERATOR PRESSES "Take the producer account with your passkey" on the admin page, and is back at the admin
 * page with the keys. `how`: the button pressed on the sign-in page's hand-over screen ("make" or "use");
 * "cancel-make": Make, the making closed at the Vault's page, and then "Try again".
 * Says everything that was pressed, and where: the walk holds the count.
 */
const take = async (how) => {
    const did = [];
    const from = p.navigations.length;
    const touched = { ...W.touched };
    const out = { did, signInPresses: 0, vaultPresses: 0, needed: [], screen: undefined, asksBeforePress: undefined, ids: undefined, again: undefined };
    // (The first return's keys are forgotten by the admin page when it is loaded again: every take starts clean.)
    await page.goto(`${ADMIN}/#/configuration?tab=sign-up`);
    await page.reload();
    await page.waitForSelector(TAKE, { timeout: T });
    check(!(await seen(BACK_WITH_KEYS)), "the admin page, loaded again, still shows returned keys");
    await page.click(TAKE);
    did.push('"Take the producer account with your passkey"');
    let chose = false, onVisit = -1, acted = false;
    closing.used = false;
    closing.next = how === "cancel-make";
    // (In that take the READING of the keys after the making is closed too, once: the first use of the passkey.)
    closing.usedGet = false;
    closing.nextGet = how === "cancel-make";
    for (const end = Date.now() + 180000; !(hostOf() === `x-admin.${root}` && (await seen(BACK_WITH_KEYS))); ) {
        if (Date.now() > end) await stuck(`the tab did not come back to the admin page with the keys; it went by ${p.navigations.slice(from).filter((n) => n.top).map((n) => `${new URL(n.url).host.split(".")[0]}${new URL(n.url).pathname}`).join(" > ") || "nowhere"}`, did);
        const at = hostOf();
        if (at === `supervisor.${root}` && (await seen("#view-handover:not([hidden]) #handover-make"))) {
            const screen = await page.evaluate(() => {
                const text = (id) => (document.getElementById(id)?.hidden ? "" : (document.getElementById(id)?.textContent ?? "")).replace(/\s+/g, " ").trim();
                return { title: text("handover-title"), detail: text("handover-detail"), notice: text("handover-notice"), make: text("handover-make"), use: text("handover-use"), others: [...document.querySelectorAll("#view-handover button")].length - 2, address: window.location.href };
            });
            if (!out.screen) {
                // THE HAND-OVER'S FIRST SCREEN: who asked, two buttons, and NOTHING ASKED OF THE DEVICE YET.
                out.screen = screen;
                await page.waitForTimeout(1500);
                out.asksBeforePress = { create: W.touched.create - touched.create, get: W.touched.get - touched.get };
                await shot(`handover-1-sign-in-first-screen${how === "make" ? "" : `-${how}`}`);
            }
            if (!chose) {
                await page.click(how === "use" ? "#handover-use" : "#handover-make");
                chose = true;
                out.signInPresses += 1;
                did.push(`the sign-in page: "${how === "use" ? screen.use : screen.make}"`);
            } else if (how === "cancel-make" && closing.used && !out.again && screen.notice) {
                // BACK ON THE SAME SCREEN after the making was closed: it says so, and the making is there again.
                out.again = screen;
                await shot("handover-1c-sign-in-try-again");
                await page.click("#handover-make");
                out.signInPresses += 1;
                did.push(`the sign-in page said "${screen.notice}": "${screen.make}"`);
            }
        } else if (at === `supervisor.${root}` && (await seen('[data-handed="returning"]')) && !out.ids) {
            out.ids = { title: (await page.locator("#acct-title").innerText().catch(() => "")).trim(), owner: (await page.locator('li[data-handed="owner"]').innerText().catch(() => "")).replace(/\s+/g, " ").trim(), active: (await page.locator('li[data-handed="active"]').innerText().catch(() => "")).replace(/\s+/g, " ").trim(), at: Date.now(), address: page.url() };
            await shot(`handover-2-sign-in-returning${how === "make" ? "" : `-${how}`}`);
            did.push(`the sign-in page: "${out.ids.title}" ${out.ids.owner}; ${out.ids.active}`);
        } else if (at === `supervisor.${root}` && (await seen('[data-handed="show"], [data-handed="return"]'))) {
            // (A press the page should not need: it is made, so that the walk can say WHICH one was needed.)
            const which = (await seen('[data-handed="return"]')) ? "return" : "show";
            if (closing.usedGet && !out.stayed) {
                // THE READING WAS CLOSED: the page offers the press and BEGINS NOTHING AGAIN BY ITSELF.
                const visits = () => p.navigations.filter((n) => n.top && new URL(n.url).host === `vault.${root}`).length;
                const before = visits();
                await page.waitForTimeout(4000);
                out.stayed = { quiet: visits() === before && hostOf() === `supervisor.${root}` && (await seen('[data-handed="show"]')), at: page.url().slice(0, 120) };
                await shot("handover-2c-sign-in-reading-closed");
            }
            const label = (await page.locator(`[data-handed="${which}"]`).first().innerText().catch(() => which)).trim();
            await page.locator(`[data-handed="${which}"]`).first().click().catch(() => {});
            out.needed.push(label);
            out.signInPresses += 1;
            did.push(`the sign-in page NEEDED "${label}"`);
        } else if (at === `vault.${root}`) {
            const visit = p.navigations.filter((n) => n.top && new URL(n.url).host === `vault.${root}`).length;
            if (visit !== onVisit) ((onVisit = visit), (acted = false));
            if (how === "cancel-make" && closing.used && !out.again) {
                // (The making was closed. Where the Vault's page stays and offers its own way back, that is pressed.)
                if (!acted && (await seen("#cancel:not([hidden])"))) {
                    const says = (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 140);
                    await page.click("#cancel").catch(() => {});
                    acted = true;
                    did.push(`the Vault's page, the making closed ("${says}"): its way back`);
                }
            } else if (closing.usedGet && !out.gaveUp) {
                // (The reading of the keys was closed: the Vault's page stays, with its button and its way back.
                // The person gives up there: its way back.)
                if (!acted && (await seen("#cancel:not([hidden])"))) {
                    const says = (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 140);
                    await page.click("#cancel").catch(() => {});
                    acted = true;
                    out.gaveUp = true;
                    did.push(`the Vault's page, the passkey prompt closed ("${says}"): its way back`);
                }
            } else if (!acted && (await seen("#act:not([hidden])"))) {
                const label = (await page.locator("#act").innerText().catch(() => "")).trim();
                await page.click("#act").catch(() => {});
                acted = true;
                out.vaultPresses += 1;
                did.push(`the Vault's page: its button ("${label}")`);
                await page.waitForTimeout(1500);
            }
        }
        await page.waitForTimeout(150);
    }
    out.backAt = Date.now();
    out.entered = p.navigations.slice(from).find((n) => n.top && new URL(n.url).host === `supervisor.${root}` && new URL(n.url).searchParams.has("handover"))?.url;
    out.returned = p.navigations.slice(from).find((n) => n.top && new URL(n.url).host === `x-admin.${root}` && n.url.includes("#keys="))?.url;
    out.touches = { create: W.touched.create - touched.create, get: W.touched.get - touched.get };
    out.read = await confirmation();
    return out;
};
/** What every take must be: the fixed return, the ids the same on both pages, nothing sent to the chain. */
const whole = async (t, what, needed = []) => {
    check(t.entered, `${what}: the tab was never at the sign-in page with a request`);
    const asked = new URL(t.entered);
    check(asked.searchParams.get("handover") === PRODUCER && asked.searchParams.get("return") === `${ADMIN}/` && /^[A-Za-z0-9_-]{43}$/.test(asked.searchParams.get("state") ?? ""), `${what}: the entry link: ${t.entered}`);
    check(t.screen && !["handover", "return", "state"].some((name) => new URL(t.screen.address).searchParams.has(name)), `${what}: the hand-over screen's address still carries the request: ${t.screen?.address}`);
    check(t.needed.join("|") === needed.join("|"), `${what}: the sign-in page needed a press of ${t.needed.map((n) => `"${n}"`).join(", ") || "nothing"}, and ${needed.map((n) => `"${n}"`).join(", ") || "none"} was to be needed (${t.did.join("; ")})`);
    check(t.ids && /^owner #\d+: [0-9a-f]{4} [0-9a-f]{4}$/.test(t.ids.owner) && /^active #\d+: [0-9a-f]{4} [0-9a-f]{4}$/.test(t.ids.active), `${what}: the sign-in page did not show the two short ids on its way back: ${JSON.stringify(t.ids)}`);
    check(t.ids.title === "Returning to the admin page…", `${what}: the sign-in page said "${t.ids.title}"`);
    check(!["handover", "return", "state"].some((name) => new URL(t.ids.address).searchParams.has(name)), `${what}: the address still carries the request: ${t.ids.address}`);
    // (The ids are there to be read: a second and more, as the page says; and not for ever.)
    check(t.backAt - t.ids.at >= 1000 && t.backAt - t.ids.at < 15000, `${what}: the short ids were shown for ${t.backAt - t.ids.at} ms before the tab went back`);
    check(t.returned, `${what}: the tab did not come back to the admin page with the keys`);
    const at = new URL(t.returned);
    check(`${at.origin}${at.pathname}${at.search}` === `${ADMIN}/`, `${what}: the return went to ${t.returned.slice(0, 120)}`);
    t.block = new URLSearchParams(at.hash.slice(1)).get("keys");
    check(JSON.parse(t.block).account === PRODUCER, `${what}: the block that came back: ${String(t.block).slice(0, 200)}`);
    check(new URLSearchParams(at.hash.slice(1)).get("state") === asked.searchParams.get("state"), `${what}: the value that came back is not the one sent`);
    check(page.url() === `${ADMIN}/#/configuration`, `${what}: the address bar: ${page.url().slice(0, 160)}`);
    check(t.read.owner === t.ids.owner && t.read.active === t.ids.active && t.read.account === PRODUCER, `${what}: the admin page shows "${t.read.account}: ${t.read.owner}; ${t.read.active}", the sign-in page "${t.ids.owner}; ${t.ids.active}"`);
    const standing = await one.producerStanding();
    check(standing.standing === "held", `${what}: the account is "${standing.standing}" before any press of Hand over`);
};

let first, second, returned;
await step(p, `THE OPERATOR presses "Take the producer account with your passkey": the SAME TAB is at the sign-in page, which says who asked and has TWO buttons, and asks nothing of the device; ONE press there, "Make a passkey for ${PRODUCER}"; the passkey is made, and the tab is BACK AT THE ADMIN PAGE BY ITSELF with ${PRODUCER} and the two short ids, which the admin page worked out itself and which EQUAL the ones the sign-in page showed on the way; nothing has been sent to the chain`, async () => {
    // (The faults: a request the node was not told of; the device asked before the person chose, so that a browser
    // with no passkey shows its own empty sheet; presses that do nothing but confirm ("Show", "Return"); the request
    // or the keys left in an address; the hand-over sent on the return, without the admin's press.)
    one.letSignInThrough();
    await one.producerStanding();
    check(await seen(TAKE), "the admin page's Producer account has no button to take it");
    check(await seen('[data-testid="producer-keys"]'), "the paste field is gone");
    first = await take("make");
    await whole(first, "the first take");
    check(first.screen.title === `Take ${PRODUCER} with your passkey` && first.screen.detail === `Make a passkey for ${PRODUCER} on this device. You then return to the admin page to finish.` && first.screen.make === `Make a passkey for ${PRODUCER}` && first.screen.use === "Use a passkey I already have" && first.screen.others === 0 && first.screen.notice === "", `the hand-over's first screen: ${JSON.stringify(first.screen)}`);
    check(first.asksBeforePress.create === 0 && first.asksBeforePress.get === 0, `before any press the device was asked: ${JSON.stringify(first.asksBeforePress)}`);
    // THE COUNT: one press on the sign-in page; the passkey made once, and asked for at most once more.
    check(first.signInPresses === 1, `the sign-in page took ${first.signInPresses} presses: ${first.did.join("; ")}`);
    check(first.touches.create === 1 && first.touches.get <= 1, `the passkey was made ${first.touches.create} times and asked for ${first.touches.get} times`);
    check((await networkPasskeys()).length === 1, `the device holds ${(await networkPasskeys()).length} passkeys for the network`);
    Object.assign(shown, { owner: first.ids.owner, active: first.ids.active, block: first.block });
    returned = first.returned;
    await shot("handover-3-admin-confirmation");
    return `${first.did.join("; ")}; presses on the sign-in page: ${first.signInPresses}; on the Vault's page: ${first.vaultPresses}; the passkey made ${first.touches.create} time, asked for ${first.touches.get} more; shown ${first.backAt - first.ids.at} ms; the admin page: ${first.read.owner}; ${first.read.active}; the address bar: ${page.url()}; the account is still held by the node`;
});

await step(p, `ABANDONED before Hand over, and TAKEN AGAIN with "Use a passkey I already have": the device is asked for the passkey it has and none is made; THE SAME two short ids come back, on both pages`, async () => {
    // (THE FAULT: other keys on a second visit: the person would hand over the keys of one visit and sign in with
    // the passkey of the other.)
    const again = await take("use");
    await whole(again, "the second take");
    check(new URL(again.entered).searchParams.get("state") !== new URL(first.entered).searchParams.get("state"), "the second request carries the first one's value");
    check(again.signInPresses === 1 && again.touches.create === 0 && again.touches.get >= 1 && again.touches.get <= 2, `the second take: ${again.signInPresses} presses, the passkey made ${again.touches.create} times and asked for ${again.touches.get} times`);
    check((await networkPasskeys()).length === 1, `the second take left the device with ${(await networkPasskeys()).length} passkeys for the network`);
    check(again.ids.owner === shown.owner && again.ids.active === shown.active && again.block === shown.block, `the second take shows "${again.ids.owner}; ${again.ids.active}", the first "${shown.owner}; ${shown.active}"`);
    second = again.entered;
    returned = again.returned;
    return `${again.did.join("; ")}; one passkey for the network before and after; both takes: ${again.ids.owner}; ${again.ids.active}`;
});

if (W.soft) console.log("NOT WALKED in WebKit: a making that is closed at the Vault's page (the software passkey answers every request at once)");
else
    await step(p, `A MAKING THAT IS CLOSED at the Vault's page leaves the person ON THE HAND-OVER'S SCREEN, which says no passkey was made and offers "Try again"; pressed, a passkey is made; THE READING OF ITS KEYS, CLOSED TOO, is not begun again by the page: it offers "Show this passkey's keys" and waits; pressed, the tab is back at the admin page with ITS keys (a passkey of its own: other keys). That passkey deleted from the device, "Use a passkey I already have" brings the first one's keys back`, async () => {
        // (The faults: a closed making that lands on the ordinary first screen with no way to go on; "Try again"
        // that does nothing; a person who closes the passkey prompt sent to the Vault's page again and again.)
        const closed = await take("cancel-make");
        check(closing.used, "the walk did not close a making");
        // (After the reading of the keys was closed too, the one press that is then the person's: "Show…".)
        await whole(closed, "the take with a closed making", [`Show this passkey's keys for ${PRODUCER}`]);
        check(closing.usedGet, "the walk did not close a reading of the keys");
        check(closed.stayed?.quiet === true, `after the reading was closed the page went on by itself: ${JSON.stringify(closed.stayed)}`);
        check(closed.again && closed.again.notice === "No passkey was made." && closed.again.make === "Try again" && closed.again.use === "Use a passkey I already have", `after the making was closed the screen is: ${JSON.stringify(closed.again)}`);
        check(closed.signInPresses === 3 && closed.touches.create >= 1, `the take with a closed making: ${closed.signInPresses} presses, made ${closed.touches.create}`);
        const made = (await networkPasskeys()).filter((k) => !k.replaced);
        check(made.length === 2 && closed.ids.owner !== shown.owner, `"Try again" made a passkey: the device holds ${made.length} for the network, and the keys are ${closed.ids.owner === shown.owner ? "the first one's" : "its own"}`);
        // (The person deletes the passkey they did not mean to keep; the first one is what the device has.)
        const firstOne = (await networkPasskeys()).reduce((a, b) => (a.signCount >= b.signCount ? a : b));
        for (const k of await networkPasskeys()) if (k.credentialId !== firstOne.credentialId) await p.cdp.send("WebAuthn.removeCredential", { authenticatorId: p.authenticatorId, credentialId: k.credentialId });
        const back = await take("use");
        await whole(back, "the take after the deleted passkey");
        check(back.ids.owner === shown.owner && back.ids.active === shown.active && back.block === shown.block, `with the second passkey deleted the keys are "${back.ids.owner}; ${back.ids.active}", the first take's "${shown.owner}; ${shown.active}"`);
        second = back.entered;
        returned = back.returned;
        return `${closed.did.join("; ")}; its keys: ${closed.ids.owner}; ${closed.ids.active}. Then, that passkey deleted: ${back.did.join("; ")}; ${back.ids.owner}; ${back.ids.active}`;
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
    check(said === `${PRODUCER} is handed over to your passkey. To enter Home as ${PRODUCER}: open Home, press "Sign in", type ${PRODUCER}, press "Log in" and use that passkey.`, `the admin page said: ${said}`);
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

await step(p, `in the same browser the operator enters Home AS THE ADMIN PAGE SAYS after the hand-over: Home, "Sign in", ${PRODUCER} typed, "Log in", the passkey: they are in Home AS ${PRODUCER}, and nothing else was pressed`, async () => {
    // (The faults: keys set on the chain that are not the ones the passkey derives again, so that the account
    // was handed to nobody; a sign-in that ends as another account, or as nobody.)
    const did = [];
    await page.goto(`${HOME}/`);
    const atHome = async () => hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER;
    let typed = false, started = false;
    const labels = [];
    for (const end = Date.now() + 180000; !(await atHome()); ) {
        if (Date.now() > end) await stuck(`the sign-in did not end in Home as ${PRODUCER}; the sign-in page's notice: "${await noticeOf(page)}"`, did);
        const once = async (what, selector) => {
            if (did.includes(what) || !(await seen(selector))) return false;
            await page.locator(selector).first().click().catch(() => {});
            did.push(what);
            return true;
        };
        if (!started && hostOf() === `home.${root}` && (await seen('#welcome [data-do="sign-in"]:visible'))) {
            labels.push((await page.locator('#welcome [data-do="sign-in"]:visible').first().innerText().catch(() => "")).trim());
            await page.locator('#welcome [data-do="sign-in"]:visible').first().click().catch(() => {});
            started = true;
            did.push("Sign in");
        } else if (!typed && (await seen("#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", PRODUCER);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            labels.push((await page.locator("#btn-create").innerText().catch(() => "")).trim());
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
    // THE ROUTE IS THE ONE THE ADMIN PAGE NAMED AFTER THE HAND-OVER, by the buttons' own words, and no other press
    // was needed. (The fault: words that send a person by a route the pages do not have, or to "Recover".)
    check(labels.join(" > ") === "Sign in > Log in", `the buttons on the way are named "${labels.join('", "')}", and the admin page says "Sign in" and "Log in"`);
    check(!did.some((d) => /Recover|Continue as/.test(d)), `the way into Home as ${PRODUCER} needed more than the admin page says: ${did.join(", ")}`);
    await shot("handover-4-home-as-producer");
    return `${did.join(", ")}; the dock's account: ${await page.evaluate(() => window.__home.account)}`;
});

await step(p, `SIGNED IN, and sent links: one nobody registered leaves the person signed in and in their app, as any visit to the sign-in page does; one the admin page DID register, for ${PRODUCER} which a key now controls, offers nothing`, async () => {
    // (The faults: a junk link that leaves a signed-in person on a first screen that does nothing; the keys' step
    // offered, or a recovery begun, for an account a key controls because a request for it is out.)
    const inHome = async (how) => {
        const end = Date.now() + T;
        while (!(hostOf() === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === PRODUCER)) {
            check(!(await seen('[data-handed], #view-handover:not([hidden])')), `${how}: the sign-in page offers the keys' step`);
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

// NOT WALKED: signing in from ANOTHER browser profile that holds only the passkey. Chromium's virtual device hands a
// credential over by CDP without the secret the vault derives keys from (the vault's page then asks for the passkey's
// password), and the software passkey of the WebKit mode is one browser context's.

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

await step(p, `AT THE END, still signed in: a link nobody registered, to the sign-in page's accounts screen, shows that screen with the one line "${NOT_FROM_ADMIN}", and "Sign out of this browser" on it signs them out`, async () => {
    // (The fault: a refused link that leaves the sign-in page half started, where its own buttons do nothing.)
    // (To the person's accounts screen, `step=manage`: with no screen named, a signed-in person is sent on to an app.)
    await page.goto(entry({ step: "manage", app: "home", path: "/" }));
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
