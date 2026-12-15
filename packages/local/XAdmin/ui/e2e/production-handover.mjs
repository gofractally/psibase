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
import { createHash, generateKeyPairSync } from "node:crypto";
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
// THE PATH OF A PERSON WHO IS NOT TOLD THE STEPS, as a tool that needs nothing but a page: part 1 calls it AT THE
// BOOT'S END, before Home's walk library can be loaded (that library wants a running node).
const HANDOVER = '[data-testid="handover-page"]';
const makeUnprompted = ({ page, root, PRODUCER, shots, touched, stuck }) => {
    const hostOf = () => new URL(page.url()).host;
    const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
    const check = (ok, what) => {
        if (!ok) throw new Error(what);
    };
    const shot = (name) => page.screenshot({ path: `${shots}/${name}.png`, fullPage: true }).catch(() => {});
    const handoverPage = async () => ({
        phase: await page.locator(HANDOVER).getAttribute("data-phase", { timeout: 60000 }).catch(() => null),
        title: (await page.locator('[data-testid="handover-title"]').innerText().catch(() => "")).trim(),
        refused: (await page.locator('[data-testid="producer-return-refused"]').innerText().catch(() => "")).trim(),
        owner: (await page.locator('[data-testid="producer-key-owner"]').innerText().catch(() => "")).trim(),
        active: (await page.locator('[data-testid="producer-key-active"]').innerText().catch(() => "")).trim(),
    });
    const W = {
        get touched() {
            return touched();
        },
    };
// From a screen to Home as the producer, the walk
// presses ONLY the screen's single primary button, by pointer where it is drawn, and fails if a screen has none
// (and does not move on by itself), has more than one, has it outside the window at 1280x720 or at 390x844, or
// needs any other press. Typing: only the producer's name on the sign-in page, where it is not filled in yet.
const PRIMARY = {
    // (The admin pages: the buttons drawn as the primary one. The sign-in page and the Vault's: their own.)
    admin: () => [...document.querySelectorAll("button, a")].filter((b) => /(^|\s)bg-primary(\s|$)/.test(b.className) && b.checkVisibility() && !b.disabled).map((b, i) => ((b.dataset.walkPrimary = String(i)), { label: b.textContent.replace(/\s+/g, " ").trim(), mark: String(i) })),
    signIn: () => [...document.querySelectorAll(".si-view:not([hidden]) .si-btn.si-primary, .si-view:not([hidden]) button[type=submit].si-btn")].filter((b) => b.checkVisibility() && !b.disabled).map((b, i) => ((b.dataset.walkPrimary = String(i)), { label: b.textContent.replace(/\s+/g, " ").trim(), mark: String(i) })),
    vault: () => [...document.querySelectorAll("#act:not([hidden])")].filter((b) => b.checkVisibility() && !b.disabled).map((b, i) => ((b.dataset.walkPrimary = String(i)), { label: b.textContent.replace(/\s+/g, " ").trim(), mark: String(i) })),
};
const SIZES = [[1280, 720], [390, 844]];
const unprompted = async (until, limit = 240000) => {
    const out = { presses: [], typed: [], screens: [], handover: [], touches: [] };
    let quietSince = Date.now(), last = "";
    for (const end = Date.now() + limit; !(await until().catch(() => false)); ) {
        if (Date.now() > end) await stuck("the path did not end in Home as the producer", out.presses.map((x) => `${x.on}: "${x.label}"`));
        const at = hostOf();
        const kind = at === `x-admin.${root}` ? "admin" : at === `supervisor.${root}` ? "signIn" : at === `vault.${root}` ? "vault" : undefined;
        if (!kind) {
            await page.waitForTimeout(300);
            continue;
        }
        if (kind === "admin" && (await seen(HANDOVER))) {
            const now = await handoverPage();
            if (now.phase && out.handover.at(-1)?.phase !== now.phase) {
                out.handover.push(now);
                if (now.phase === "sending") await shot("C-handing-over-1280");
            }
            check(now.phase !== "ready" && now.phase !== "failed" && now.phase !== "refused", `the hand-over's page is "${now.phase}": ${now.title} ${now.refused}`);
        }
        // (The name, where the sign-in page has a field for it and it is empty: typed. Nothing else is.)
        if (kind === "signIn") {
            const field = page.locator(".si-view:not([hidden]) input[type=text]:visible, .si-view:not([hidden]) input:not([type]):visible").first();
            if ((await field.count()) && (await field.inputValue().catch(() => "x")) === "") {
                await field.fill(PRODUCER);
                out.typed.push(`${new URL(page.url()).pathname}${new URL(page.url()).search.slice(0, 60)}`);
                await page.waitForTimeout(600);
            }
        }
        const found = await page.evaluate(PRIMARY[kind]).catch(() => []);
        const key = `${kind} ${new URL(page.url()).pathname}${new URL(page.url()).hash.split("?")[0]} [${found.map((f) => f.label).join(" | ")}]`;
        if (key !== last) ((last = key), (quietSince = Date.now()));
        if (found.length === 0) {
            // (A screen that moves on by itself: "Returning…", "Handing over…", the Vault at work. Not for ever.)
            if (Date.now() - quietSince > 45000) await stuck(`a screen has NO primary button and did not move on in 45 s: ${key}`, out.presses.map((x) => `${x.on}: "${x.label}"`));
            await page.waitForTimeout(250);
            continue;
        }
        // (The hand-over's page as it stands when its button is there: what it says is held with the press.)
        if (kind === "admin" && (await seen(HANDOVER))) {
            const now = await handoverPage();
            if (now.phase && out.handover.at(-1)?.phase !== now.phase) out.handover.push(now);
        }
        check(found.length === 1, `a screen has ${found.length} primary buttons (${found.map((f) => `"${f.label}"`).join(", ")}): ${key}`);
        check(!out.presses.some((x) => x.key === key), `the press of "${found[0].label}" did nothing: the screen is the same (${key})`);
        // ON THE SCREEN WITHOUT SCROLLING, at both sizes; and pressed by pointer where it is drawn.
        const target = page.locator(`[data-walk-primary="${found[0].mark}"]`).first();
        const n = out.presses.length + 1;
        for (const [width, height] of SIZES) {
            await page.setViewportSize({ width, height });
            await page.waitForTimeout(250);
            const box = await target.boundingBox();
            await page.screenshot({ path: `${shots}/F-${n}-${kind}-${width}.png` }).catch(() => {});
            check(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= width && box.y + box.height <= height, `at ${width}x${height} the button "${found[0].label}" is at ${JSON.stringify(box)}: not on the screen without scrolling (${key})`);
        }
        await page.setViewportSize({ width: SIZES[0][0], height: SIZES[0][1] });
        await page.waitForTimeout(250);
        const box = await target.boundingBox();
        const before = { ...W.touched };
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        out.presses.push({ key, on: kind, label: found[0].label, at: page.url().slice(0, 200) });
        out.touches.push({ after: found[0].label, before });
        quietSince = Date.now();
        await page.waitForTimeout(700);
    }
    return out;
};

    return { unprompted, PRIMARY, SIZES };
};
// HANDOVER_BRANCHES=1: the other walk of the same pages, on a chain of its own: what a return does that is not the
// one path (refused returns, a touch that was closed, a hold that lapsed, a hand-over that failed). The default
// walk takes the account at the boot's end, and none of those can be walked on a chain whose account is taken.
const BRANCHES = process.env.HANDOVER_BRANCHES === "1";
/** What the walk from the boot's end found (the default walk): held for the steps that say it. */
let atEnd;
const atBootEnd = async (W) => {
    one.letSignInThrough();
    const page = W.page;
    const root = `${W.host}:${W.port}`;
    const navigations = [];
    page.on("framenavigated", (f) => navigations.push({ top: f === page.mainFrame(), url: f.url() }));
    const stuck = async (what, did) => {
        throw new Error(`${what} (did: ${did.join(", ") || "nothing"}); the tab is at ${page.url().slice(0, 140)} and says: ${(await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 400)}`);
    };
    const tools = makeUnprompted({ page, root, PRODUCER: W.producer, shots: process.env.SHOTS ?? "/tmp", touched: () => W.touched, stuck });
    await page.setViewportSize({ width: 1280, height: 720 });
    const touched = { ...W.touched };
    const out = await tools.unprompted(async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === W.producer);
    atEnd = { out, navigations, touched, after: { ...W.touched } };
};
const handOff = await one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: "prod", openSignup: true, ...(BRANCHES ? {} : { atBootEnd }) });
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
await step(p, "THE BOOT PAID THE MINER'S POT BY ITSELF: the mining service holds 1,000,000 of the network's token, and nobody pressed anything for it", async () => {
    // (The fault, met by hand: a chain whose admin was left to find \"Pay the miner's pot\" among the settings.)
    const holds = await potHolds();
    check(holds === 10_000_000_000n || !BRANCHES, `the mining service holds ${holds} units: not the 1,000,000.0000 the boot pays`);
    const standing = await one.producerStanding();
    check(standing.standing === (BRANCHES ? "held" : "handed-over"), `the admin page reads the producer's account as "${standing.standing}": ${standing.said}`);
    return `the pot's service holds ${holds} units; ${standing.said}`;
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
const networkPasskeys = async () => (await passkeys()).filter((k) => String(k.rpId ?? "").startsWith("vault."));
/** A P-256 public key of the walk's own, as the block writes one (DER, lowercase hex). */
const madeKey = (curve = "prime256v1") => generateKeyPairSync("ec", { namedCurve: curve }).publicKey.export({ type: "spki", format: "der" }).toString("hex");
const blockOf = (account, owner = madeKey(), active = madeKey()) => JSON.stringify({ account, owner: { key: owner, seq: "0" }, active: { key: active, seq: "0" } });
/** A key's short id, worked out here apart from the pages: SHA-256 over the DER bytes, 8 hex characters in two groups. */
const shortIdOf = (hex) => createHash("sha256").update(Buffer.from(hex, "hex")).digest("hex").slice(0, 8).replace(/^(....)/, "$1 ");
/** The chain's key record of the producer's account, as the key service says it. */
const keyRecord = async () => JSON.parse((await one.askChain(`auth-sig.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ account(name: "${PRODUCER}") { owner { key seq } active { key seq } } }` })).text).data?.account ?? null;
const BANNER_TAKE = '[data-testid="producer-take-banner"] [data-testid="producer-take"]';
/** The hand-over's own page, as it stands. */
const handoverPage = async (of = page) => ({
    phase: await of.locator(HANDOVER).getAttribute("data-phase", { timeout: T }).catch(() => null),
    title: (await of.locator('[data-testid="handover-title"]').innerText().catch(() => "")).trim(),
    refused: (await of.locator('[data-testid="producer-return-refused"]').innerText().catch(() => "")).trim(),
    owner: (await of.locator('[data-testid="producer-key-owner"]').innerText().catch(() => "")).trim(),
    active: (await of.locator('[data-testid="producer-key-active"]').innerText().catch(() => "")).trim(),
});

if (BRANCHES) {
    await step(p, "THE PASTE FIELD is still in Setup, Sign-up, for a browser where the tab cannot be sent: a block pasted there shows its two short ids, and nothing is sent without the press", async () => {
        // (The fault: the way by hand lost with the new one.)
        const owner = madeKey(), active = madeKey();
        const read = await one.pasteProducerKeys(blockOf(PRODUCER, owner, active));
        check(!read.refused, `the admin page refused the block: ${read.refused}`);
        check(read.account === PRODUCER && read.owner.endsWith(shortIdOf(owner)) && read.active.endsWith(shortIdOf(active)), `pasted, the admin page shows "${read.owner}; ${read.active}"; the keys' ids are ${shortIdOf(owner)} and ${shortIdOf(active)}`);
        await page.fill('[data-testid="producer-keys"]', "");
        const standing = await one.producerStanding();
        check(standing.standing === "held", `after a paste with no press the account is "${standing.standing}"`);
        return `${read.owner}; ${read.active}; the account is still held by the node`;
    });

    await step(p, `A RETURN THAT IS NOT THE ANSWER TO THIS TAB'S OWN REQUEST, WHOLE AND EXACT, DOES NOTHING: it comes to a page that says "${NOT_ASKED_HERE}" and the account stays the node's: keys of another kind, keys for another account, a value nobody registered, no value; and this tab's own value in a browser with no admin session`, async () => {
        // (Nobody compares short ids before the keys are set: the page finishes by itself. So everything but the one
        // return is refused. The faults: keys a link carries set on the account; a request used by another browser.)
        // (The tab is still kept from the sign-in page here, as in part 1: a press of Take registers a request, takes
        // the admin's touch, and the tab stays.)
        const ask = async () => {
            await page.goto(`${ADMIN}/#/dashboard`);
            await page.reload();
            await page.waitForSelector(BANNER_TAKE, { timeout: T });
            await page.evaluate(() => window.sessionStorage.removeItem("x-admin.handover-request"));
            await page.click(BANNER_TAKE);
            const state = await page.waitForFunction(() => JSON.parse(window.sessionStorage.getItem("x-admin.handover-request") ?? "null")?.state, null, { timeout: T }).then((h) => h.jsonValue());
            check(/^[A-Za-z0-9_-]{43}$/.test(state), `the value the page made: ${state}`);
            return state;
        };
        const refused = async (link, how, of = page) => {
            await of.goto("about:blank");
            await of.goto(link);
            await of.waitForSelector(HANDOVER, { timeout: T });
            await of.waitForTimeout(1500);
            const at = await handoverPage(of);
            check(at.phase === "refused" && at.refused === NOT_ASKED_HERE && at.owner === "", `${how}: the page is "${at.phase}" and says "${at.refused || at.title}"`);
            check(of.url() === `${ADMIN}/#/handover`, `${how}: the address bar: ${of.url().slice(0, 160)}`);
            const record = await keyRecord();
            check(record === null, `${how}: a key now controls ${PRODUCER}: ${JSON.stringify(record).slice(0, 160)}`);
        };
        const did = [];
        await refused(`${ADMIN}/#keys=${encodeURIComponent(blockOf(PRODUCER, madeKey("secp384r1")))}&state=${await ask()}`, "this tab's value, with a key of a curve the chain does not verify");
        did.push("a key of another kind");
        const same = madeKey();
        await refused(`${ADMIN}/#keys=${encodeURIComponent(blockOf(PRODUCER, same, same))}&state=${await ask()}`, "this tab's value, with one key given twice");
        did.push("one key twice");
        await refused(`${ADMIN}/#keys=${encodeURIComponent(blockOf("alice"))}&state=${await ask()}`, "this tab's value, with keys for another account");
        did.push("keys for another account");
        await refused(`${ADMIN}/#keys=${encodeURIComponent(blockOf(PRODUCER))}&state=${"A".repeat(43)}`, "a value nobody registered");
        await refused(`${ADMIN}/#keys=${encodeURIComponent(blockOf(PRODUCER))}`, "no value");
        did.push("a value nobody registered", "no value");
        // IN A BROWSER WITH NO ADMIN SESSION this tab's own, still unused value is nothing: the admin page asks who it is.
        const state = await ask();
        await v.page.goto(`${ADMIN}/#keys=${encodeURIComponent(blockOf(PRODUCER))}&state=${state}`);
        await v.page.waitForSelector('[data-testid^="admin-login"]', { timeout: T });
        await v.page.waitForTimeout(1500);
        check(!(await seen(HANDOVER, v.page)) || (await handoverPage(v.page)).phase === "refused", "a browser with no admin session was shown the hand-over's page");
        check((await keyRecord()) === null, "a return opened in a browser with no admin session set keys");
        did.push("this tab's value in a browser with no admin session");
        const standing = await one.producerStanding();
        check(standing.standing === "held", `after all of them the account is "${standing.standing}"`);
        return `${did.join("; ")}; the account is still held by the node`;
    });


    if (W.soft) console.log("NOT WALKED in WebKit: the admin's passkey prompt closed at Take (the software passkey answers every request)");
    else
        await step(p, `THE ADMIN CLOSES THE PASSKEY PROMPT AT "Take ${PRODUCER} with your passkey": they are where they were, the button still there, with one plain line that nothing was started; nothing was registered and the tab went nowhere`, async () => {
            // (The faults: a closed prompt that leaves a blank or broken page; a request registered with no consent.)
            const closing = { next: false };
            await p.context.exposeBinding("__walkCloseAdminTouch", () => (closing.next ? ((closing.next = false), true) : false));
            await p.context.addInitScript(() => {
                if (!window.location.host.startsWith("x-admin.") || !navigator.credentials) return;
                const realGet = navigator.credentials.get.bind(navigator.credentials);
                navigator.credentials.get = async (options) => {
                    if (options?.publicKey && (await window.__walkCloseAdminTouch())) throw new DOMException("The operation either timed out or was not allowed.", "NotAllowedError");
                    return realGet(options);
                };
            });
            await page.goto(`${ADMIN}/#/dashboard`);
            await page.reload();
            await page.waitForSelector(BANNER_TAKE, { timeout: T });
            await page.evaluate(() => window.sessionStorage.removeItem("x-admin.handover-request"));
            closing.next = true;
            await page.click(BANNER_TAKE);
            const said = (await page.locator('[data-testid="producer-take-banner"] [data-testid="producer-take-said"]').innerText({ timeout: T })).trim();
            check(said === "The passkey was not touched, so nothing was started.", `the page said: "${said}"`);
            check(!closing.next, "the walk did not close a prompt");
            await page.waitForTimeout(1500);
            check(page.url() === `${ADMIN}/#/dashboard` && (await seen(BANNER_TAKE)) && !(await page.locator(BANNER_TAKE).isDisabled()), `after the closed prompt the tab is at ${page.url()} and the button is ${(await seen(BANNER_TAKE)) ? "there" : "gone"}`);
            check((await page.evaluate(() => window.sessionStorage.getItem("x-admin.handover-request"))) === null, "a request was kept in the tab although the prompt was closed");
            return `"${said}"; still on the dashboard, the button there; nothing kept`;
        });

    await step(p, `THE RETURN COMES AFTER THE ADMIN'S TOUCH HAS LAPSED (more than four and a half minutes after Take): a page with ONE button, "Hand over"; pressed, THE HAND-OVER FAILS (the node's vault answers that it cannot sign now): a page that says so in plain words with ONE button, "Try again"; pressed, the account is handed over and the page says "${PRODUCER} is yours."`, async () => {
        // (The faults: a return that finds its touch too old and sends a signature request the vault must refuse; a
        // failure that drops the person back among the settings, or that cannot be tried again.)
        const { PRIMARY } = makeUnprompted({ page, root, PRODUCER, shots, touched: () => W.touched, stuck });
        const one_button = async (label, phase) => {
            await page.waitForSelector(`${HANDOVER}[data-phase="${phase}"]`, { timeout: T });
            const found = await page.evaluate(PRIMARY.admin);
            check(found.length === 1 && found[0].label === label, `the "${phase}" page has the primary buttons ${found.map((f) => `"${f.label}"`).join(", ") || "none"}: "${label}" alone was to be there`);
            const box = await page.locator(`[data-walk-primary="${found[0].mark}"]`).first().boundingBox();
            const { width, height } = page.viewportSize();
            check(box && box.y >= 0 && box.y + box.height <= height && box.x >= 0 && box.x + box.width <= width, `"${label}" is not on the screen: ${JSON.stringify(box)}`);
            return box;
        };
        // (Take, with the tab kept from the sign-in page: the request and the touch are this tab's.)
        await page.goto(`${ADMIN}/#/dashboard`);
        await page.reload();
        await page.waitForSelector(BANNER_TAKE, { timeout: T });
        await page.evaluate(() => window.sessionStorage.removeItem("x-admin.handover-request"));
        await page.click(BANNER_TAKE);
        const state = await page.waitForFunction(() => JSON.parse(window.sessionStorage.getItem("x-admin.handover-request") ?? "null")?.state, null, { timeout: T }).then((h) => h.jsonValue());
        // THE CLOCK: the request is five minutes old when its return arrives (its time is put back; nothing waits).
        const lapsed = await page.evaluate(() => {
            const kept = JSON.parse(window.sessionStorage.getItem("x-admin.handover-request"));
            const held = !!kept.touch;
            kept.at -= 5 * 60 * 1000;
            window.sessionStorage.setItem("x-admin.handover-request", JSON.stringify(kept));
            return held;
        });
        check(lapsed, "no touch was kept with the request at the Take press");
        const owner = madeKey(), active = madeKey();
        const before = { ...W.touched };
        await page.goto("about:blank");
        await page.goto(`${ADMIN}/#keys=${encodeURIComponent(blockOf(PRODUCER, owner, active))}&state=${state}`);
        let box = await one_button("Hand over", "ready");
        const ready = await handoverPage();
        check(ready.title === `${PRODUCER}'s passkey is ready` && ready.owner === `owner: ${shortIdOf(owner)}`, `the page says "${ready.title}" with "${ready.owner}"`);
        check(W.touched.get === before.get && (await keyRecord()) === null, "the lapsed return asked for the passkey or sent something by itself");
        await shot("C-ready-hand-over");
        // THE FIRST TRY FAILS: the vault's answer to the signature, once.
        let failedOnce = false;
        const refuseOnce = (route) => (failedOnce ? route.fallback() : ((failedOnce = true), route.fulfill({ status: 503, contentType: "application/json", body: JSON.stringify({ error: "The node's vault cannot sign just now." }) })));
        await p.context.route((url) => url.pathname === "/vault/sign-as-accounts", refuseOnce);
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        box = await one_button("Try again", "failed");
        const failed = { title: (await handoverPage()).title, said: (await page.locator('[data-testid="handover-said"]').innerText()).trim() };
        check(failed.title === `${PRODUCER} was not handed over` && failed.said === "The node's vault cannot sign just now." && (await keyRecord()) === null, `the page says "${failed.title}": "${failed.said}"`);
        check(page.url() === `${ADMIN}/#/handover`, `after the failure the tab is at ${page.url()}`);
        await shot("C-failed-try-again");
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        await page.waitForSelector(`${HANDOVER}[data-phase="done"]`, { timeout: T });
        await p.context.unroute((url) => url.pathname === "/vault/sign-as-accounts", refuseOnce).catch(() => undefined);
        const done_ = await handoverPage();
        const record = await keyRecord();
        const derOf = (pem) => Buffer.from(String(pem).replace(/-----[^-]+-----|\s/g, ""), "base64").toString("hex");
        check(done_.title === `${PRODUCER} is yours.` && record && derOf(record.owner.key) === owner && derOf(record.active.key) === active, `the page says "${done_.title}"; the chain's keys: ${JSON.stringify(record).slice(0, 160)}`);
        // (One touch for each try: the one that failed, and the one that went through.)
        check(W.touched.get - before.get === 2, `the passkey was asked for ${W.touched.get - before.get} times for the two tries`);
        const found = await page.evaluate(PRIMARY.admin);
        check(found.length === 1 && found[0].label === `Open Home as ${PRODUCER}`, `the Done page's primary buttons: ${found.map((f) => f.label).join(", ")}`);
        return `"${ready.title}": "Hand over"; "${failed.title}": "${failed.said}": "Try again"; "${done_.title}"; the chain has the keys that came back`;
    });
    console.log("(The branches walk ends here: the account is handed to keys of the walk's own, so nobody enters Home as it.)");
    await one.close({ keep: process.env.KEEP_RUNNING === "1" }).catch(() => undefined);
    await done();
    process.exit(0);
}

let walked;
await step(p, `A PERSON WHO IS NOT TOLD THE STEPS, FROM THE SCREEN "Boot" LEADS TO, pressing only each screen's one primary button: "Take ${PRODUCER} with your passkey" at the boot's end, "Make a passkey for ${PRODUCER}" on the sign-in page; the tab comes BACK BY ITSELF and the admin page HANDS THE ACCOUNT OVER BY ITSELF, on a page of its own that then says "${PRODUCER} is yours."; "Open Home as ${PRODUCER}", the passkey: IN HOME AS ${PRODUCER}. Every button on the screen without scrolling at 1280x720 and at 390x844`, async () => {
    // (The fault this path is for, met by hand on 2026-12-15: every walk green, and the person never found the
    // button that sends the hand-over, far down a page of settings.)
    // IT WAS WALKED AT THE BOOT'S END (part 1 called it there: `atBootEnd`), from the screen "Boot" led to, with
    // nothing pressed in between but the end screen's Details. Here it is held to what it must be.
    check(atEnd, "part 1 did not walk on from the boot's end");
    walked = atEnd.out;
    const nav = atEnd.navigations;
    const touched = atEnd.touched;
    const labels = walked.presses.map((x) => x.label);
    // THE PRESSES, and no other: Take; Make a passkey; Open Home as; and on the sign-in page the one that logs in.
    // FOUR PRESSES, AND NOTHING TYPED: the name is already in the sign-in page's last screen.
    // (The last button reads "Log in", on a screen that names the account.)
    check(labels.join(" | ") === [`Take ${PRODUCER} with your passkey`, `Make a passkey for ${PRODUCER}`, `Open Home as ${PRODUCER}`, "Log in"].join(" | "), `the presses: ${labels.map((l) => `"${l}"`).join(", ")}`);
    check(walked.typed.length === 0, `the path needed typing at ${walked.typed.join(", ")}`);
    check(!labels.some((l) => /Hand over|Finish|Show this passkey|Return to|Try again/.test(l)), `a press the path should not need: ${labels.map((l) => `"${l}"`).join(", ")}`);
    // THE HAND-OVER'S PAGE: it sent by itself, and said so once.
    const phases = walked.handover.map((h) => h.phase);
    check(phases.at(-1) === "done" && phases.every((ph) => ph === "sending" || ph === "done"), `the hand-over's page went by ${phases.join(" > ")}`);
    const done = walked.handover.at(-1);
    walked.entered = nav.find((n) => n.top && new URL(n.url).host === `supervisor.${root}` && new URL(n.url).searchParams.has("handover"))?.url;
    walked.returned = nav.find((n) => n.top && new URL(n.url).host === `x-admin.${root}` && n.url.includes("#keys="))?.url;
    check(walked.entered && walked.returned, "the tab was not at the sign-in page with a request, or did not come back with keys");
    const back = new URL(walked.returned);
    const block = JSON.parse(new URLSearchParams(back.hash.slice(1)).get("keys"));
    check(`${back.origin}${back.pathname}${back.search}` === `${ADMIN}/` && block.account === PRODUCER, `the return: ${walked.returned.slice(0, 140)}`);
    check(done.title === `${PRODUCER} is yours.` && done.owner === `owner: ${shortIdOf(block.owner.key)}` && done.active === `active: ${shortIdOf(block.active.key)}`, `the page said "${done.title}" with "${done.owner}; ${done.active}"; the keys that came back have the ids ${shortIdOf(block.owner.key)} and ${shortIdOf(block.active.key)}`);
    // THE CHAIN HAS THOSE KEYS, and no other.
    const record = await keyRecord();
    // (The key service says a key as PEM: the same DER bytes.)
    const derOf = (pem) => Buffer.from(String(pem).replace(/-----[^-]+-----|\s/g, ""), "base64").toString("hex");
    check(record && derOf(record.owner.key) === block.owner.key && derOf(record.active.key) === block.active.key, `the chain's keys for ${PRODUCER}: ${JSON.stringify(record).slice(0, 200)}`);
    walked.record = record;
    // WHERE "Open Home as" WENT, and what the sign-in page still asked for there.
    const home = nav.find((n) => n.top && new URL(n.url).host === `supervisor.${root}` && new URL(n.url).searchParams.get("intent") === "login")?.url;
    check(home && new URL(home).search === `?${new URLSearchParams({ app: "home", path: "/", step: "account", intent: "login", name: PRODUCER })}`, `"Open Home as ${PRODUCER}" went to ${home}`);
    // THE PROMPTS, counted: the admin's passkey once (at Take), the producer's made once and used for its keys and
    // for Home.
    const prompts = { create: atEnd.after.create - touched.create, get: atEnd.after.get - touched.get };
    // (Take: the admin's own passkey, once. Make a passkey: made once, and not asked for again. Open Home: none.
    // Log in: the producer's passkey, once.)
    check(prompts.create === 1 && prompts.get === 2, `the passkey prompts on the path: made ${prompts.create}, used ${prompts.get}; one making and two uses were to be all`);
    const per = walked.touches.map((t, i) => ({ after: t.after, create: (walked.touches[i + 1]?.before.create ?? atEnd.after.create) - t.before.create, get: (walked.touches[i + 1]?.before.get ?? atEnd.after.get) - t.before.get }));
    check(JSON.stringify(per.map((x) => [x.create, x.get])) === JSON.stringify([[0, 1], [1, 0], [0, 0], [0, 1]]), `the prompts after each press: ${per.map((x) => `"${x.after}": made ${x.create}, used ${x.get}`).join("; ")}`);
    walked.per = per;
    check((await networkPasskeys()).length === 1, `the device holds ${(await networkPasskeys()).length} passkeys for the network`);
    walked.prompts = prompts;
    await shot("D-home-as-producer");
    return `presses: ${walked.presses.map((x) => `${x.on}: "${x.label}"`).join("; ")}; typed: ${walked.typed.length ? `the name, ${walked.typed.length} time(s) (${walked.typed.join(", ")})` : "nothing"}; the hand-over's page: ${phases.join(" > ")}, "${done.title}" ${done.owner}; ${done.active}; passkey prompts: ${per.map((x) => `"${x.after}": made ${x.create}, used ${x.get}`).join("; ")}; the keys are ${block.owner.key.includes("2b8104000a") ? "secp256k1" : block.owner.key.includes("2a8648ce3d030107") ? "P-256" : "of another curve"}; from the boot's end`;
});

await step(p, `THE HAND-OVER WAS SENT ONCE, and its return is good once: the same address loaded again in the admin's tab says "${NOT_ASKED_HERE}" and the chain's keys for ${PRODUCER} are the same; the entry link that began it now gets the sign-in page's "${NOT_FROM_ADMIN}"; and the admin pages have no banner any more`, async () => {
    // (The faults: a reload of the return's address sending the hand-over again; a return replayed; an entry link
    // good a second time.)
    await page.goto("about:blank");
    await page.goto(walked.returned);
    await page.waitForSelector(HANDOVER, { timeout: T });
    await page.waitForTimeout(2500);
    const at = await handoverPage();
    check(at.phase === "refused" && at.refused === NOT_ASKED_HERE, `the return, loaded again: the page is "${at.phase}" and says "${at.refused || at.title}"`);
    check(JSON.stringify(await keyRecord()) === JSON.stringify(walked.record), "the chain's keys changed on a reload of the return");
    // (The hand-over's own address with nothing to finish: the page of an account that is handed over.)
    await page.goto(`${ADMIN}/#/handover`);
    await page.reload();
    await page.waitForSelector(`${HANDOVER}[data-phase="done"]`, { timeout: T });
    await v.page.goto(walked.entered);
    await refusedEntry(v.page, "the entry link, after its return was taken");
    await page.goto(`${ADMIN}/#/dashboard`);
    await page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
    await page.waitForTimeout(6000);
    check(!(await seen('[data-testid="producer-take-banner"]')), "the dashboard still offers to take the account");
    const standing = await one.producerStanding();
    check(standing.standing === "handed-over", `the admin page reads the account as "${standing.standing}"`);
    return `the return again: refused, the keys unchanged; the entry link: refused; no banner; ${standing.said}`;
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
