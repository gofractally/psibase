// THE FAUCET ON A PRODUCTION CHAIN, end to end (gofractally/psibase#2506): on a chain made by the admin page's
// Create (the Production set, a node with no test flag, visitors asked to sign in), the operator pays the miner's
// pot from the admin page with one touch of the passkey; a person who signed up opens Mining from the dock,
// presses Start, sees ONE amount earned grow while their wallet is sent nothing, presses Claim ONCE, and their
// wallet has the whole of it (gofractally/psibase#2550).
//
// Nothing is set up by hand: mining was started as a faucet by its own package's scripts at the boot, and listed
// in the store by them. The chain is made by part 1 of the production walk
// (packages/local/XAdmin/ui/e2e/production-walk.mjs, `partOne`), in THIS process: the admin's passkey is in that
// walk's browser and does not move to another.
//
//   node production-faucet.mjs <build-dir> <https-port> <chain-dir> [the person's name]
//   HASHED_USER=1 node production-faucet.mjs <build-dir> <https-port> <chain-dir>
//   PSIBASE_HOST  the network's host name, under .localhost
//   PSIBASE_CA    the directory of the CA that signs it (ca.pem, ca.key); required
//   POT           what the operator pays, in the network's token [1000000]
//   MINE_SECONDS  how long the person mines after the first payment, for the figure "paid a minute" [60]
//   NO_REFUSALS=1 in that time the chain must refuse NONE of the proofs the page sends it
//   PAID_AT_LEAST what the person must be paid a minute in that time, at least (half the figure with no delay)
//   DELAY_MS      every request of the person's browser to the node is held this long before it is sent,
//                 from the press of Start on: a person far from the node [0]
// Run from a directory that holds node_modules/playwright-core, part 1 as production-walk-node.mjs, Home's
// e2e/lib.mjs, and apps.txt (rust/psibase_client_plugin), as tools/landing/production-walk.sh lays them out; and
// names.mjs AS A LINK to the tree's packages/user/Tokens/ui/e2e/names.mjs (not a copy: that file reads the tree's
// own account coder by its place in the tree).
//
// THE PERSON'S NAME IS DRAWN ON PURPOSE, AND BOTH RUNS ARE THE WALK (names.mjs; gofractally/psibase#2608). An
// account's number keeps its name readable only where the name fits it; any other name is HASHED (its number reads
// back as # and thirteen letters), and which of the two a name is depends on its letters. This walk drew a name at
// random, which was hashed about three times in four, and was red or green by the draw: the store's "Add" was
// dropped for a hashed account (gofractally/psibase#2718, item 9). So:
//   - by default the name is READABLE: the walk of the faucet, the same every run;
//   - with HASHED_USER=1 it is HASHED: the same steps, each then the test that the store, the wallet and Mining know
//     their user by number. It is as much the walk as the other, and is run beside it;
//   - a name given on the command line is taken as it is.
// The walk says the name and its kind before anything else.
//
// NOT SHOWN: a real passkey device; a real sign-up provider (the development provider stands for it); Safari.
// Each step names the fault it catches.
import path from "node:path";
import { hashedName, kindOf, readableName } from "./names.mjs";

const [build, port, chainDir, nameGiven] = process.argv.slice(2);
if (!build || !/^\d+$/.test(port ?? "") || !chainDir || !process.env.PSIBASE_CA) {
    console.error("usage: PSIBASE_CA=<the CA's directory> [HASHED_USER=1] node production-faucet.mjs <build-dir> <https-port> <chain-dir> [the person's name]");
    process.exit(2);
}
const name = nameGiven ?? (process.env.HASHED_USER === "1" ? hashedName("min") : readableName("min"));
console.log(`the person: ${kindOf(name)}${nameGiven ? ", given on the command line" : process.env.HASHED_USER === "1" ? ", drawn hashed on purpose (HASHED_USER=1)" : ", drawn readable"}`);
const POT = process.env.POT ?? "1000000";
const MINE_SECONDS = Number(process.env.MINE_SECONDS ?? 60);
const DELAY_MS = Number(process.env.DELAY_MS ?? 0);

const one = await import("./production-walk-node.mjs");
const handOff = await one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: "prod", openSignup: true });
// However this ends, the node part 1 started is stopped by its PID.
process.on("exit", () => {
    if (process.env.KEEP_RUNNING === "1") return void console.log(`the node is left running (pid ${handOff.node.pid})`);
    try {
        process.kill(handOff.node.pid);
    } catch {}
});
if (handOff.walk.failed.length || !handOff.signup.open) {
    console.log(`part 1 did not leave a chain with sign-up open (${handOff.walk.failed.join("; ") || handOff.signup.openWhy}): the faucet is not walked`);
    process.exit(1);
}

// (Home's walk library takes the port and the host as its own script would be given them.)
process.argv[2] = String(handOff.network.httpsPort);
process.env.PSIBASE_HOST = handOff.network.host;
process.env.PSIBASE_CA = path.dirname(handOff.network.caCert);
const { person, step, check, carryOn, frameOf, root, T, done } = await import("./lib.mjs");

const p = await person({ width: 1280, height: 1000 });
const { page } = p;
const measured = {};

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
    else if (!(await screen.isVisible())) {
        await page.click("#net");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    }
    await screen.waitFor({ state: "visible", timeout: T });
    const icon = `#track .slot[data-key="${app}"] .launch`;
    await page.waitForSelector(icon, { state: "attached", timeout: T });
    const at = await inView(icon);
    check(at.why === undefined, `the icon of ${app} is not in view on the home screen: ${at.why}`);
    await page.mouse.click(at.x, at.y);
    await page.waitForFunction((app) => window.__home?.active === app, app, { timeout: T });
};
/**
 * WHAT THE PERSON'S WALLET SHOWS of the network's token: the wallet's own page, in the dock, brought to the front.
 * (The token service tells an account's amounts to that account's wallet and to nobody else's page.)
 * `yours`: what the person can spend; `held`: what waits for them, kept by whoever sent it (a new account's
 * wallet lets what others send wait until the person claims it). `until`: waited for, for 45 s.
 */
const walletShows = async (until) => {
    await open("tokens");
    let wallet;
    for (const end = Date.now() + T; Date.now() < end && !(wallet = frameOf(page, "tokens")); ) await page.waitForTimeout(200);
    check(wallet, "the dock made no frame for the wallet");
    // (The wallet's row shows one short number; the amounts in full ride on it, each only where it is not zero.)
    await wallet.locator('[data-testid="token-total"][data-yours]').first().waitFor({ timeout: T });
    const figure = async (which) => Number(((await wallet.locator(`[data-testid="token-total"][data-${which}]`).first().getAttribute(`data-${which}`, { timeout: 1000 }).catch(() => "0")) ?? "0").replace(/,/g, "")) || 0;
    const read = async () => ({ yours: await figure("yours"), held: await figure("held-for-you") });
    let shown = await read();
    for (const end = Date.now() + 45000; until && Date.now() < end && !until(shown); ) {
        await page.waitForTimeout(500);
        shown = await read();
    }
    return { ...shown, wallet };
};
/** The figure "Earned" of the Mining page: what the person has earned and not claimed. */
const earnedOf = async () => Number(/([0-9][0-9,.]*)/.exec(await mining.locator("#earned").innerText())?.[1].replace(/,/g, "") ?? NaN);
/** ONE press of Claim on the Mining page (brought to the front); the amount the page says was claimed. */
const claimOnce = async () => {
    await open("mining");
    await mining.locator("#claim:not([disabled])").click({ timeout: T });
    await mining.locator("#claimed").waitFor({ timeout: 120000 });
    const said = (await mining.locator("#claimed").innerText()).replace(/\s+/g, " ").trim();
    check(/^Claimed /.test(said), `after Claim the page says: ${said}`);
    return Number(/([0-9][0-9,.]*)/.exec(said)?.[1].replace(/,/g, "") ?? NaN);
};

await step(p, `the operator pays ${POT} into the miner's pot at the admin page, with ONE touch of the passkey, and the page says what the pot holds`, async () => {
    // (The faults: mining not started by its package at the boot, so that the admin page has no pot to show; the
    // payment made with no touch, or with two; a payment that waits because the service never accepted the token,
    // so that the pot still holds nothing.)
    // (What the pot held before is what Create paid into it, if it did: the payment adds to it.)
    const said = await one.payMinerPot(POT);
    const held = (words) => Number(/^The pot holds ([0-9,.]+) /.exec(words)?.[1].replace(/,/g, "") ?? NaN);
    check(held(said.before) >= 0, `before this payment, the page said: ${said.before}`);
    check(held(said.after) === held(said.before) + Number(POT), `the page said "${said.before}", and after the payment of ${POT}: ${said.after}`);
    check(/that is [1-9][0-9,]* more windows\.$/.test(said.after), `the page does not say how many windows that pays: ${said.after}`);
    return `${said.before} -> ${said.after}`;
});

await step(p, `a person signs up by passkey through the operator's invite and is in Home as ${name}`, async () => {
    await page.goto(handOff.signup.url);
    await page.waitForSelector("#providers button", { timeout: T });
    await carryOn(p, name, async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === name, 150000);
    return `${name} is in Home`;
});

await step(p, `${name}'s wallet, opened from the dock, shows the invite's gift of the network's token and no more`, async () => {
    // (A new account arrives in the welcome: the bar's Home leaves it for the landing page.)
    await page.waitForFunction((name) => window.__home?.account === name && window.__home?.store.read === true, name, { timeout: T });
    await page.click("#net");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
    const gift = Number(handOff.signup.gift);
    const shown = await walletShows((w) => w.yours === gift);
    check(shown.yours === gift && shown.held === 0, `the wallet shows ${shown.yours} and ${shown.held} held for the person; the invite's gift is ${gift}`);
    measured.before = shown.yours;
    return `yours ${shown.yours}, held for you ${shown.held}`;
});

await step(p, "Mining is in the store's list behind the App Store's icon on the person's home screen under the dock's name, and the person adds it to their apps", async () => {
    // (The faults: Mining not in the Production set, or not listed by its package, so that nobody can add it; a
    // listing under a name the dock does not use.)
    await page.click("#net");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
    // (Said, not held here: the icons of a new person's home screen before they add anything. Home's own walk holds it.)
    await page.waitForSelector("#track .slot", { timeout: T });
    const mine = await page.evaluate(() => [...document.querySelectorAll("#track .slot .name")].map((name) => name.textContent));
    // (The store's list is behind the App Store's icon.)
    await page.locator('#track .slot[data-key="appstore"] .launch').click({ timeout: T });
    await page.waitForSelector("#store-screen:not([hidden])", { timeout: T });
    const row = page.locator('#store [data-store-app="mining"]').first();
    await row.waitFor({ timeout: T });
    const words = (await row.innerText()).replace(/\s+/g, " ").trim();
    check(/\bMining\b/.test(words), `the store's row for mining says: ${words}`);
    await page.locator('#store [data-add="mining"]').first().click({ timeout: T });
    await page.waitForFunction(() => window.__home?.store.apps.includes("mining"), null, { timeout: 90000 });
    return `${words.slice(0, 120)}; the home screen before: ${mine.join(", ")}`;
});

let mining;
await step(p, "the person opens Mining from the dock: its page comes up in its frame, as the person, and says it pays a faucet's pot", async () => {
    // (The faults: a page the dock cannot frame; a page that does not know who is signed in, in the dock.)
    await open("mining");
    for (const end = Date.now() + T; Date.now() < end && !(mining = frameOf(page, "mining")); ) await page.waitForTimeout(200);
    check(mining, "the dock made no frame for mining");
    await mining.waitForSelector("#start", { timeout: T });
    const status = (await mining.locator("#status").innerText()).trim();
    check(status.includes(`@${name}`), `the page does not say whom it pays: ${status}`);
    const pot = (await mining.locator("#pot").innerText()).replace(/\s+/g, " ").trim();
    return `${status}; ${pot}`;
});

await step(p, "the person presses Start: a proof is found and taken by the chain", async () => {
    // (The faults: rules no browser meets in a person's patience; a proof the chain refuses.)
    // (A person far from the node: each request of their browser waits before it leaves.)
    if (DELAY_MS > 0) await p.context.route("**/*", async (route) => (await new Promise((sent) => setTimeout(sent, DELAY_MS)), route.continue().catch(() => undefined)));
    measured.pressed = Date.now();
    await mining.click("#start");
    await mining.waitForSelector("#stop", { timeout: T });
    await mining.waitForFunction(() => Number(document.querySelector("#proofs")?.textContent?.replace(/\D+/g, "")) >= 1, null, { timeout: 120000 });
    measured.firstProof = (Date.now() - measured.pressed) / 1000;
    const first = await mining.locator("#found li").first().getAttribute("data-state");
    check(first === "waiting" || first === "credited", `the first proof is ${first}: ${await mining.locator("#found").innerText()}`);
    measured.rate = (await mining.locator("#rate").innerText()).replace(/\s+/g, " ").trim();
    return `a first proof ${measured.firstProof.toFixed(1)} s after the press; ${measured.rate}; target ${(await mining.locator("#target").innerText()).replace(/\s+/g, " ").trim()}`;
});

await step(p, `the window's pot is shared: the Mining page shows ONE amount earned, and ${name}'s WALLET is sent nothing for it yet (no transfer a proof)`, async () => {
    // (The faults: a pot that pays nothing, because nobody filled it or the service does not hold the token; a
    // transfer for each proof, each waiting in the wallet to be accepted by itself.)
    for (const end = Date.now() + 180000; !((await earnedOf()) > 0); ) {
        if (Date.now() > end) throw new Error(`nothing was earned in 180 s; the page: ${(await mining.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 500)}`);
        await page.waitForTimeout(500);
    }
    measured.firstPaid = (Date.now() - measured.pressed) / 1000;
    const earned = await earnedOf();
    check((await mining.locator("#claim").count()) === 1 && (await mining.locator("#claim").isEnabled()), "the page does not offer its one Claim button for the amount");
    const shown = await walletShows();
    check(shown.yours === measured.before && shown.held === 0, `the wallet shows ${shown.yours} (${measured.before} before mining) and ${shown.held} held for the person: something was sent before any Claim`);
    return `earned ${measured.firstPaid.toFixed(1)} s after the press (the page: ${earned}); the wallet: yours ${shown.yours}, held for you ${shown.held}`;
});

await step(p, "with the wallet in front the miner PAUSED (its page says so, and its hashes a second came to 0); Mining in front again: it goes on", async () => {
    // (The fault: a page that goes by the document's own visibility, which in a frame the dock keeps in the back
    // still says "visible": the miner hashes behind another app.)
    const status = async () => (await mining.locator("#status").innerText()).replace(/\s+/g, " ").trim();
    const rate = async () => (await mining.locator("#rate").innerText()).replace(/\s+/g, " ").trim();
    // (The wallet has been in front since the step before: the page's figure of hashes a second is of the last
    // five seconds, and comes to 0 when nothing hashes.)
    let said = await status();
    let behind = await rate();
    for (const end = Date.now() + 15000; Date.now() < end && !(/Paused/.test(said) && /(^|\D)0$/.test(behind)); ) {
        await page.waitForTimeout(500);
        said = await status();
        behind = await rate();
    }
    check(/Paused/.test(said), `behind the wallet the page says: ${said}`);
    check(/(^|\D)0$/.test(behind), `behind the wallet the page still hashes: ${behind}`);
    await open("mining");
    let front = await rate();
    for (const end = Date.now() + 20000; Date.now() < end && (/(^|\D)0$/.test(front) || !/Mining for/.test(await status())); ) {
        await page.waitForTimeout(500);
        front = await rate();
    }
    check(/Mining for/.test(await status()) && !/(^|\D)0$/.test(front), `in front again the page says: ${await status()}; ${front}`);
    return `in the back: "${said}", ${behind}; in front again: ${front}`;
});

await step(p, `mining for ${MINE_SECONDS} s more, in front: what one browser is paid in a minute`, async () => {
    const from = await earnedOf();
    const at = Date.now();
    const counted = () => mining.evaluate(() => { const c = window.__mining; return c ? { found: c.found, sent: c.sent, taken: c.taken, refused: c.refused, dropped: c.dropped, landed: c.landed.slice() } : null; });
    const c0 = await counted();
    const states = () => mining.locator("#found li").evaluateAll((rows) => rows.reduce((n, r) => ((n[r.getAttribute("data-state")] = (n[r.getAttribute("data-state")] ?? 0) + 1), n), {}));
    await page.waitForTimeout(MINE_SECONDS * 1000);
    const to = await earnedOf();
    const minutes = (Date.now() - at) / 60000;
    measured.perMinute = (to - from) / minutes;
    check(to > from, `nothing more was earned in ${MINE_SECONDS} s`);
    measured.rate = (await mining.locator("#rate").innerText()).replace(/\s+/g, " ").trim();
    // (How the proofs in the page's list stand: one "refused" was not taken by the chain.)
    measured.states = await states();
    const c1 = await counted();
    if (c0 && c1) {
        const d = (k) => c1[k] - c0[k];
        const landed = c1.landed.slice(c0.landed.length);
        const ages = landed.map((l) => l.age).sort((a, b) => a - b);
        const ms = landed.map((l) => l.ms).sort((a, b) => a - b);
        const mid = (list) => (list.length ? list[Math.floor(list.length / 2)] : "-");
        measured.counts = { found: d("found"), sent: d("sent"), taken: d("taken"), refused: d("refused"), dropped: d("dropped") };
        measured.perMinuteCounts = Object.fromEntries(Object.entries(measured.counts).map(([k, v]) => [k, Number((v / minutes).toFixed(1))]));
        measured.ages = `age in blocks of the named block when the chain answered: median ${mid(ages)}, most ${ages.at(-1) ?? "-"}; of the refused: ${landed.filter((l) => !l.taken).map((l) => l.age).sort((a, b) => a - b).join(",").slice(0, 80) || "none"}; a submit took median ${mid(ms)} ms, most ${ms.at(-1) ?? "-"} ms`;
    }
    // (The page lists its newest 12 proofs, and counts those the chain took.)
    const newest = Object.values(measured.states).reduce((a, b) => a + b, 0);
    measured.refusedShare = newest > 0 ? (measured.states.refused ?? 0) / newest : 0;
    measured.why = await mining.locator('#found li[data-state="refused"]').first().innerText().catch(() => "");
    // (Against the figure with no delay: a person far from the node is to be paid at least half of it.)
    if (process.env.PAID_AT_LEAST) check(measured.perMinute >= Number(process.env.PAID_AT_LEAST), `paid ${measured.perMinute.toFixed(1)} a minute, under the ${process.env.PAID_AT_LEAST} asked for`);
    if (process.env.NO_REFUSALS === "1") check((measured.counts?.refused ?? 1) === 0, `the chain refused ${measured.counts?.refused} of the ${measured.counts?.sent} proofs the page sent it in this time (${measured.ages})`);
    return `delay ${DELAY_MS} ms; a minute: ${JSON.stringify(measured.perMinuteCounts ?? {})}; ${measured.ages ?? ""}; of the newest ${newest} proofs ${measured.states.refused ?? 0} were refused${measured.why ? ` ("${measured.why.replace(/\s+/g, " ").slice(0, 110)}")` : ""}; all: ${JSON.stringify(measured.states)}; ${(to - from).toFixed(4)} in ${(minutes * 60).toFixed(0)} s: ${measured.perMinute.toFixed(1)} a minute; ${(await mining.locator("#proofs").innerText()).replace(/\s+/g, " ").trim()}; ${measured.rate}`;
});

await step(p, `ONE press of Claim on the Mining page: all that ${name} earned is in their WALLET as ONE transfer held for them (a new account's wallet lets what others send wait), and the page's amount starts again from nothing`, async () => {
    // (The faults: a claim that pays part; a transfer for each proof after all; an amount the page keeps after
    // it was claimed.)
    const before = await walletShows();
    const earned = await earnedOf();
    const claimed = await claimOnce();
    check(claimed >= earned - 0.0001, `the page showed ${earned} earned and says it claimed ${claimed}`);
    // (Mining goes on: what is earned after the claim is a new, smaller amount.)
    const left = await earnedOf();
    check(left < claimed, `after the claim the page still shows ${left} earned (${claimed} was claimed)`);
    const shown = await walletShows((w) => w.held >= before.held + claimed - 0.0001);
    check(shown.held >= before.held + claimed - 0.0001 && shown.yours === before.yours, `the wallet shows yours ${shown.yours} (${before.yours} before) and ${shown.held} held (${before.held} before); ${claimed} was claimed`);
    measured.held = shown.held;
    return `claimed ${claimed}; the wallet: yours ${shown.yours}, held for you ${before.held} -> ${shown.held}; the page now shows ${left} earned`;
});

await step(p, `${name} tells the wallet ONCE to take the network's token in automatically (the wallet's own switch); the next Claim on the Mining page then LANDS in the balance, with nothing pressed in the wallet`, async () => {
    // (The faults: a claim that only ever waits; a switch that changes nothing of what mining pays.) The choice
    // is the person's and the wallet's: no app sets it for them (the token service's state of the account for
    // that token; it is for every sender of the token, not for mining alone).
    const { wallet } = await walletShows();
    await wallet.getByText("Change", { exact: true }).first().click({ timeout: T });
    const auto = wallet.locator("#token-auto-accept");
    await auto.waitFor({ timeout: T });
    if ((await auto.getAttribute("aria-checked")) !== "true") await auto.click();
    await wallet.locator('#token-auto-accept[aria-checked="true"]').waitFor({ timeout: T });
    const then = await walletShows();
    measured.heldAtSwitch = then.held;
    // Mining in front again, mining on, until there is an amount; then the one press.
    await open("mining");
    for (const end = Date.now() + 120000; Date.now() < end && !((await earnedOf()) > 0); ) await page.waitForTimeout(1000);
    check((await earnedOf()) > 0, "nothing more was earned in 120 s");
    const claimed = await claimOnce();
    const shown = await walletShows((w) => w.yours >= then.yours + claimed - 0.0001);
    check(shown.yours >= then.yours + claimed - 0.0001 && shown.held === then.held, `after the switch and a claim of ${claimed} the wallet shows ${shown.yours} as the person's to spend (${then.yours} before) and ${shown.held} held (${then.held} before)`);
    measured.landed = shown.yours - then.yours;
    return `claimed ${claimed}: yours ${then.yours} -> ${shown.yours} with nothing pressed in the wallet; held for you ${then.held} -> ${shown.held}`;
});

await step(p, `what ${name} claimed BEFORE the switch still waits for them in the wallet, and one Claim there takes it`, async () => {
    // (The fault: a transfer made before the person's choice lost, or no longer the person's to take.)
    const before = await walletShows((w) => w.held > 0);
    check(before.held > 0, `nothing is held for ${name} any more: ${before.held} (it was ${measured.heldAtSwitch} at the switch)`);
    await before.wallet.getByRole("link", { name: "Wallet", exact: true }).first().click({ timeout: T }).catch(() => undefined);
    await before.wallet.getByRole("button", { name: "Claim", exact: true }).first().click({ timeout: T });
    // (The wallet asks once more, with room for a memo: the same word again.)
    await before.wallet.getByRole("dialog").getByRole("button", { name: "Claim", exact: true }).click({ timeout: T });
    // (It was ONE transfer: nothing is held after it. BOTH figures are waited for: the wallet is in front already, so
    // nothing is pressed between its Claim and this reading, and the row's "held for you" falls a moment before
    // "yours" rises.)
    const shown = await walletShows((w) => w.held === 0 && w.yours > before.yours);
    check(shown.held === 0 && shown.yours > before.yours, `after the wallet's Claim it shows yours ${shown.yours} (${before.yours} before) and ${shown.held} held (${before.held} before)`);
    await open("mining");
    return `held for you ${before.held} -> ${shown.held}; yours ${before.yours} -> ${shown.yours}`;
});

await step(p, "Stop stops it", async () => {
    await mining.click("#stop");
    await mining.waitForSelector("#start", { timeout: T });
    return (await mining.locator("#earned").innerText()).replace(/\s+/g, " ").trim();
});

console.log(`measured: a first proof ${measured.firstProof?.toFixed(1)} s after Start; the first amount earned ${measured.firstPaid?.toFixed(1)} s after Start; ${measured.perMinute?.toFixed(1)} of the token a minute for one browser (${measured.rate})`);
await one.close({ keep: process.env.KEEP_RUNNING === "1" }).catch(() => undefined);
await done();
