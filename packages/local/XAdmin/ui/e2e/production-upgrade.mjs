// UPGRADING AND INSTALLING PACKAGES ON A PRODUCTION CHAIN AFTER THE HAND-OVER, as the producer's account, with the
// person's key and no other authority: the owner's rule, "an upgrade is authorized by the producer's account key,
// with the code and the site's files changed in one atomic transaction".
//
// THE TOOL IS THE COMMAND LINE WITH A KEY FILE (`psibase install --sign <file>`), which is the one tool on head
// that sends a package's install. A person whose key is held by a passkey has no key file: so the person is STOOD
// IN FOR by keys this walk makes (part 1 with its hand-over, HAND_OVER=1), and what is shown here is THE CHAIN'S
// side on a live node, not a passkey-only person's path. That gap is the finding (see the report of 2026-12-14).
//
//   node production-upgrade.mjs <build-dir> <https-port> <chain-dir>
//   PSIBASE_HOST, PSIBASE_CA   as production-walk.mjs (part 1, run first, in this process)
//   UPGRADED_PACKAGES          a directory with index.json and a Mining.psi that differs from the build's in three
//                              ways: its page says "(Upgraded.)", its scripts' faucet rule `freshness` is 24 (the
//                              build's: 30), and its service's code is other code. Required.
// Run from a directory laid out as tools/landing/production-walk.sh lays one out.
//
// Each step names the fault it catches.
import { execFile, execFileSync } from "node:child_process";
import { createHash, generateKeyPairSync } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const [build, port, chainDir] = process.argv.slice(2);
const UPGRADED = process.env.UPGRADED_PACKAGES;
if (!build || !/^\d+$/.test(port ?? "") || !chainDir || !process.env.PSIBASE_CA || !UPGRADED || !fs.existsSync(path.join(UPGRADED, "Mining.psi"))) {
    console.error("usage: PSIBASE_CA=<the CA's directory> UPGRADED_PACKAGES=<dir with the upgraded Mining.psi> node production-upgrade.mjs <build-dir> <https-port> <chain-dir>");
    process.exit(2);
}
const one = await import("./production-walk-node.mjs");
const handOff = await one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: "prod", openSignup: true, handOver: true });
process.on("exit", () => {
    try {
        process.kill(handOff.node.pid);
    } catch {}
});
if (handOff.walk.failed.length || handOff.chain.producerStanding !== "handed-over") {
    console.log(`part 1 did not leave a chain whose producer account is handed over (${handOff.walk.failed.join("; ") || handOff.chain.producerStanding}): nothing is upgraded`);
    process.exit(1);
}
process.argv[2] = String(handOff.network.httpsPort);
process.env.PSIBASE_HOST = handOff.network.host;
process.env.PSIBASE_CA = path.dirname(handOff.network.caCert);
const { person, step, check, carryOn, frameOf, root, T, rand, done } = await import("./lib.mjs");

const host = handOff.network.host;
const PRODUCER = handOff.chain.producer;
const keys = { active: path.join(chainDir, "walk-person-active.pem"), owner: path.join(chainDir, "walk-person-owner.pem"), nobody: path.join(chainDir, "walk-nobody.pem") };
fs.writeFileSync(keys.nobody, generateKeyPairSync("ec", { namedCurve: "prime256v1" }).privateKey.export({ type: "pkcs8", format: "pem" }), { mode: 0o600 });

/** The command line against this node, as somebody the node knows (the admin's chain token: it is asked queries). */
const commandLine = async (args) => [handOff.tools.psibase, [...args, "-a", `https://${host}:${handOff.network.httpsPort}/`, "--ca", handOff.network.caCert, "--token", await one.adminToken("chain")]];
const P = async (args) => {
    const [bin, all] = await commandLine(args);
    return new Promise((resolve) => execFile(bin, all, { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, said: `${out}${err}` })));
};
const lastWords = (said) => said.split("\n").map((l) => l.trim()).filter(Boolean).slice(-3).join(" | ").slice(0, 400);

/** What anybody is served of the Mining app now: the id of its page (the bytes of `/`), and the faucet's freshness rule. */
const seenNow = async () => {
    const [pageOf, rules] = await Promise.all([
        one.ask(`mining.${host}`, "/", { headers: { Accept: "text/html", "Accept-Encoding": "br" } }),
        one.ask(`mining.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: "{ rules { freshness } }" }) }),
    ]);
    return { page: createHash("sha256").update(pageOf.text).digest("hex").slice(0, 8), freshness: JSON.parse(rules.text).data.rules.freshness };
};
/** The code the account `mining` runs, as the chain's own record says. */
const listed = async () => JSON.parse((await one.ask(`appstore.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "query { apps(first: 48) { edges { node { account name } } } }" })).text).data.apps.edges.map((e) => e.node);

const name = `u${rand()}pw`;
const p = await person({ width: 1280, height: 1000 });
const { page } = p;
/**
 * WHERE A PERSON PRESSES A THING: its middle, once it is at rest, if it is IN VIEW (drawn, whole inside the window,
 * and on top at its middle); else why it is not. Looked at for 3 s: a menu that was closed fades over what is under it.
 */
const inView = async (selector) => {
    for (const end = Date.now() + 3000; ; await page.waitForTimeout(100)) {
        const at = await page.evaluate(async (selector) => {
            const node = document.querySelector(selector);
            if (!node) return { why: "it is not in the page" };
            let box = node.getBoundingClientRect();
            for (let still = 0, n = 0; still < 2 && n < 120; n += 1) {
                await new Promise((drawn) => (requestAnimationFrame(drawn), setTimeout(drawn, 100)));
                const now = node.getBoundingClientRect();
                still = now.left === box.left && now.top === box.top && now.width === box.width && now.height === box.height ? still + 1 : 0;
                box = now;
            }
            if (!box.width || !box.height) return { why: "it is not drawn" };
            if (box.left < 0 || box.top < 0 || box.right > innerWidth || box.bottom > innerHeight) return { why: `it is not whole inside the window (${Math.round(box.left)} to ${Math.round(box.right)} of ${innerWidth} across, ${Math.round(box.top)} to ${Math.round(box.bottom)} of ${innerHeight} down)` };
            const x = box.left + box.width / 2, y = box.top + box.height / 2; // prettier-ignore
            const top = document.elementFromPoint(x, y);
            return top && node.contains(top) ? { x, y } : { why: `${top ? `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}` : "nothing of the page"} is drawn over it` };
        }, selector);
        if (at.why === undefined || Date.now() > end) return at;
    }
};
/**
 * THE PERSON'S PRESS ON AN APP: its icon on Home's home screen. The home screen is brought to the front first where
 * it is not (the store's list is up: its "‹ Home"; an app is in front: the network's button, then "Home"). The icon
 * is pressed where it is drawn and ONLY IN VIEW: one that is not (on another page of the home screen, in a folder,
 * not among the person's apps) stops the step with the reason; this walk's person has few apps and arranges none.
 * An app that is in front already is not pressed for.
 */
const open = async (app) => {
    if ((await page.evaluate(() => window.__home?.active)) === app) return;
    const screen = page.locator("#launcher-root:not([hidden]) #track");
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible()) await page.click("#store-back");
    else if (!(await screen.isVisible())) await toDesktop();
    await screen.waitFor({ state: "visible", timeout: T });
    const icon = `#track .slot[data-key="${app}"] .launch`;
    await page.waitForSelector(icon, { state: "attached", timeout: T });
    const at = await inView(icon);
    check(at.why === undefined, `the icon of ${app} is not in view on the home screen: ${at.why}`);
    await page.mouse.click(at.x, at.y);
    await page.waitForFunction((app) => window.__home?.active === app, app, { timeout: T });
};
const toDesktop = async () => {
    await page.click("#net");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
};
const addFromStore = async (app) => {
    await toDesktop();
    // (The store's list is behind the App Store's icon on the home screen.)
    await page.locator('#track .slot[data-key="appstore"] .launch').click({ timeout: T });
    await page.waitForSelector("#store-screen:not([hidden])", { timeout: T });
    await page.locator(`#store [data-store-app="${app}"]`).first().waitFor({ timeout: T });
    await page.locator(`#store [data-add="${app}"]`).first().click({ timeout: T });
    await page.waitForFunction((app) => window.__home?.store.apps.includes(app), app, { timeout: 90000 });
};
const frameWords = async (app, selector) => {
    let frame;
    for (const end = Date.now() + T; Date.now() < end && !(frame = frameOf(page, app)); ) await page.waitForTimeout(200);
    check(frame, `the dock made no frame for ${app}`);
    await frame.locator(selector).first().waitFor({ timeout: T });
    return (await frame.locator(selector).first().innerText()).replace(/\s+/g, " ").trim();
};

let before;
await step(p, `a person (${name}) signs up, adds Mining and opens it in the dock: the page and the faucet's rule are those of the package the chain was made with`, async () => {
    await page.goto(handOff.signup.url);
    await page.waitForSelector("#providers button", { timeout: T });
    await carryOn(p, name, async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === name, 150000);
    await page.waitForFunction((name) => window.__home?.account === name && window.__home?.store.read === true, name, { timeout: T });
    await addFromStore("mining");
    await open("mining");
    const what = await frameWords("mining", "#what");
    check(!what.includes("(Upgraded.)"), `the page already says: ${what}`);
    before = await seenNow();
    check(before.freshness === 30, `the faucet's freshness is ${before.freshness} before any upgrade`);
    return `"${what}"; page ${before.page}, freshness ${before.freshness}`;
});

await step(p, "the upgrade sent with NO signature, and with a key that is nobody's, is refused by the chain, and nothing of the app changes", async () => {
    // (The fault: an upgrade anybody can send. That the node's own key is refused too is held by part 1's last step.)
    const said = [];
    for (const [who, sign] of [["no signature", []], ["a key of nobody's", ["--sign", keys.nobody]]]) {
        const r = await P(["install", "--package-source", UPGRADED, "--reinstall", "-y", ...sign, "Mining"]);
        check(r.code !== 0, `the upgrade with ${who} was taken: ${lastWords(r.said)}`);
        check(/uthoriz|signature|claim/i.test(r.said) && !/Usage:|error sending request|certificate/i.test(r.said), `with ${who} the command did not reach the chain's refusal: ${lastWords(r.said)}`);
        said.push(`${who}: ${lastWords(r.said).slice(0, 160)}`);
    }
    const now = await seenNow();
    check(now.page === before.page && now.freshness === before.freshness, `after the refused upgrades: page ${now.page}, freshness ${now.freshness}`);
    return said.join(" || ");
});

let after;
await step(p, `THE UPGRADE, as the producer's account's authority, signed with the PERSON'S key: taken; and at every moment anybody was served the old page with the old rule or the new page with the new rule, never one with the other`, async () => {
    // (The faults: an authority for upgrades that is not the producer's account key; code switched in one block
    // and pages in another, so that for a block people run old pages against new code or the reverse.)
    const samples = [];
    let watching = true;
    const watch = (async () => {
        while (watching) {
            samples.push(await seenNow().catch(() => undefined));
            await new Promise((again) => setTimeout(again, 120));
        }
    })();
    let r = await P(["install", "--package-source", UPGRADED, "--reinstall", "-y", "--sign", keys.active, "Mining"]);
    let with_ = "the active key";
    if (r.code !== 0 && /uthoriz/i.test(r.said)) {
        // (What the chain asks of an auth-sig account for this is said, not assumed.)
        const refusal = lastWords(r.said);
        r = await P(["install", "--package-source", UPGRADED, "--reinstall", "-y", "--sign", keys.owner, "Mining"]);
        with_ = `the owner key (the active key was refused: ${refusal.slice(0, 140)})`;
    }
    check(r.code === 0, `the upgrade was refused: ${lastWords(r.said)}`);
    for (const end = Date.now() + 20000; Date.now() < end; ) {
        after = await seenNow();
        if (after.page !== before.page && after.freshness !== before.freshness) break;
        await new Promise((again) => setTimeout(again, 300));
    }
    await new Promise((more) => setTimeout(more, 1500));
    watching = false;
    await watch;
    check(after.page !== before.page && after.freshness === 24, `after the upgrade: page ${after.page} (before: ${before.page}), freshness ${after.freshness}`);
    const pairs = samples.filter(Boolean).map((s) => `${s.page}/${s.freshness}`);
    const kinds = [...new Set(pairs)];
    const old = `${before.page}/${before.freshness}`, fresh = `${after.page}/${after.freshness}`;
    check(kinds.every((k) => k === old || k === fresh), `somebody was served a mix: ${kinds.join(", ")} (old ${old}, new ${fresh})`);
    check(pairs.includes(old) && pairs.includes(fresh) && pairs.lastIndexOf(old) < pairs.indexOf(fresh), `the readings do not go from the old pair to the new once: ${kinds.join(", ")}`);
    return `signed with ${with_}; ${pairs.length} readings while it was sent: ${pairs.filter((x) => x === old).length} of the old pair (${old}), then ${pairs.filter((x) => x === fresh).length} of the new (${fresh}), no other`;
});

await step(p, "in the person's browser: Mining, loaded again in the dock, is the upgraded page, and the service runs by the upgraded rule", async () => {
    // (The fault: an upgrade the chain took and people do not get.)
    await page.reload();
    await page.waitForFunction((name) => window.__home?.account === name, name, { timeout: T });
    await open("mining").catch(() => undefined);
    const what = await frameWords("mining", "#what");
    check(what.includes("(Upgraded.)"), `the page says: ${what}`);
    return `"${what}"; freshness ${(await seenNow()).freshness}`;
});

await step(p, "A PACKAGE THAT IS NOT ON THE CHAIN, Forum, is installed the same way: it lists itself in the store, and the person adds it and opens it in the dock", async () => {
    // (The faults: an install only a boot can do; a package that is installed and that nobody can find or open.)
    check(!(await listed()).some((a) => a.account === "forum"), "forum is listed before it is installed");
    const packages = path.join(build, "share/psibase/packages");
    let r = await P(["install", "--package-source", packages, "-y", "--sign", keys.active, "Forum"]);
    if (r.code !== 0 && /uthoriz/i.test(r.said)) r = await P(["install", "--package-source", packages, "-y", "--sign", keys.owner, "Forum"]);
    check(r.code === 0, `the install was refused: ${lastWords(r.said)}`);
    let apps = await listed();
    for (const end = Date.now() + 20000; Date.now() < end && !apps.some((a) => a.account === "forum"); ) {
        await new Promise((again) => setTimeout(again, 500));
        apps = await listed();
    }
    const card = apps.find((a) => a.account === "forum");
    check(card?.name === "Forum", `the store lists: ${apps.map((a) => `${a.account} "${a.name}"`).join(", ")}`);
    await page.reload();
    await page.waitForFunction((name) => window.__home?.account === name && window.__home?.store.read === true, name, { timeout: T });
    await addFromStore("forum");
    await open("forum");
    const words = await frameWords("forum", "body");
    check(words.length > 0, "Forum's page in the dock is empty");
    return `the store: forum "${card.name}"; in the dock: "${words.slice(0, 100)}"`;
});

await one.close({ keep: false }).catch(() => undefined);
await done();
