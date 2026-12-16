// THE HAND-OVER OF THE PRODUCER'S ACCOUNT, BOTH HALVES, end to end: on a chain made by the admin page's Create (the
// Production set, a node with no test flag), the operator opens sign-up and pays the miner's pot while the node
// still holds the producer's account; then presses "Take the producer account with your passkey" on the admin page.
// THE SAME TAB goes to the network's sign-in page, which the node tells that the request is its admin page's; the
// operator's passkey gives its public keys for the account at the Vault's page; a button brings the tab back to
// the admin page with them; the admin page shows their short ids and hands the account over with one touch; and
// the operator signs in to Home AS THE PRODUCER'S ACCOUNT, from whose Wallet they then pay the miner's pot.
// Nothing is copied or pasted on that path, and there is no other: no field takes keys by hand.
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
/** What an element says NOW, or "" where it is not there: asked of the page at once, with no wait for what is absent by design. */
const textNow = (of, selector) => of.evaluate((sel) => document.querySelector(sel)?.innerText?.replace(/\s+/g, " ").trim() ?? "", selector).catch(() => "");
/**
 * The hand-over's own page, as it stands. The page itself is waited for (its phase); its key lines are drawn a
 * moment after it wherever it has keys (every phase but "refused" and "nothing"), and are waited for there and
 * only there; what a phase does not show is read as "" at once. A STEP THAT EXPECTS A LINE HOLDS IT TO ITS WORDS:
 * a line that should be there and is not reads "" and fails that check.
 */
const handoverPageOf = async (of, timeout) => {
    const phase = await of.locator(HANDOVER).getAttribute("data-phase", { timeout }).catch(() => null);
    if (phase && phase !== "refused" && phase !== "nothing") await of.waitForSelector('[data-testid="producer-key-owner"]', { timeout: 10000 }).catch(() => undefined);
    const [title, refused, owner, active] = await Promise.all(["handover-title", "producer-return-refused", "producer-key-owner", "producer-key-active"].map((id) => textNow(of, `[data-testid="${id}"]`)));
    return { phase, title, refused, owner, active };
};
const makeUnprompted = ({ page, root, PRODUCER, shots, touched, stuck }) => {
    const hostOf = () => new URL(page.url()).host;
    const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
    const check = (ok, what) => {
        if (!ok) throw new Error(what);
    };
    const shot = (name) => page.screenshot({ path: `${shots}/${name}.png`, fullPage: true }).catch(() => {});
    const handoverPage = () => handoverPageOf(page, 60000);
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
        out.presses.push({ key, on: kind, label: found[0].label, at: page.url().slice(0, 200), when: Date.now() });
        out.touches.push({ after: found[0].label, before });
        quietSince = Date.now();
        await page.waitForTimeout(700);
    }
    return out;
};

    return { unprompted, PRIMARY, SIZES };
};
// HANDOVER_BRANCHES=1: the other walk of the same pages, on a chain of its own: what a return does that is not the
// one path (refused returns, keys nobody proved to hold, a touch that was closed, a consent that is no longer good,
// a hand-over that failed). The default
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
    // EVERYTHING THE ADMIN PAGE WRITES TO ITS STORAGE on the way is kept for the step that holds it to what it may
    // keep of a request (the tab leaves the admin page at "Take", so its storage is watched, not read after).
    const stored = [];
    await W.context.exposeBinding("__walkStored", (_source, key, value) => void stored.push({ key, value }));
    const watch = () => {
        if (!window.location.host.startsWith("x-admin.") || window.__walkWatch) return;
        window.__walkWatch = true;
        const real = Storage.prototype.setItem;
        Storage.prototype.setItem = function (key, value) {
            void window.__walkStored(String(key), String(value));
            return real.call(this, key, value);
        };
    };
    await W.context.addInitScript(watch);
    await page.evaluate(watch);
    // EVERY NAVIGATION ON THE WAY, FOR COUNTING (nothing fails on it): the tab's own, each as a whole document
    // loaded or as a change within the document it has, its `load`, and the frames inside it that load a
    // document.
    const events = [];
    const place = (url) => {
        try {
            const at = new URL(url);
            // (The request's value and the keys are not kept: the host, the path, and the page's own place.)
            return `${at.host}${at.pathname}${at.hash.startsWith("#/") ? at.hash.split("?")[0] : at.hash ? "#…" : ""}${at.search ? "?…" : ""}`;
        } catch {
            return String(url).slice(0, 60);
        }
    };
    // (By the walk's own listeners, which every engine has: a whole document is a navigation of the tab that a
    // document was answered for since its last one; any other navigation of the tab is a change within the
    // document it has.)
    let answered = false;
    page.on("response", (r) => {
        const asked = r.request();
        if (asked.isNavigationRequest() && asked.frame() === page.mainFrame() && (r.status() < 300 || r.status() >= 400)) answered = true;
    });
    page.on("framenavigated", (f) => {
        if (f !== page.mainFrame()) return void (f.url() !== "about:blank" && events.push({ when: Date.now(), what: "frame", at: place(f.url()), in: place(page.url()) }));
        events.push({ when: Date.now(), what: answered ? "document" : "within", at: place(f.url()) });
        answered = false;
    });
    page.on("load", () => events.push({ when: Date.now(), what: "load" }));
    const touched = { ...W.touched };
    const out = await tools.unprompted(async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === W.producer);
    atEnd = { out, navigations, touched, after: { ...W.touched }, stored, events: [...events], ended: Date.now() };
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
// (WALK_BROWSER=webkit is part 1's: THE OPERATOR's browser, already open, is WebKit with a software passkey. Home's
// walk library has since learned the same name for ITS browser, the visitor's here, whose `person` needs
// Chromium's virtual passkey device: the visitor stays in Chromium, as it was before the library read the name.)
if (process.env.WALK_BROWSER === "webkit") process.env.WALK_BROWSER = "webkit-operator-only";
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
/** This tab's own request answered with one key for both: said as what it is (src/lib/handover-return.ts). */
const SAME_KEY_TWICE = "The passkey returned the same key twice, so nothing was handed over.";
/** What the sign-in page says in its notice. */
const noticeOf = (of) => textNow(of, "#acct-notice:not([hidden]), #mg-notice:not([hidden]), #notice:not([hidden])");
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
// (Keys the walk holds and their proofs, the block a return carries, the chain's id: part 1's.)
const { chainId, heldKey, provenBlock } = one;
/** WHAT THE TAB KEEPS OF A REQUEST AFTER "Take": the account, the value and when it runs out; and nothing of the admin's touch anywhere in the page's storage. */
const keptInTab = async () => {
    const kept = await page.evaluate(() => ({ request: JSON.parse(window.sessionStorage.getItem("x-admin.handover-request") ?? "null"), session: { ...window.sessionStorage }, local: { ...window.localStorage } }));
    check(kept.request && Object.keys(kept.request).sort().join() === "account,expires,state", `the tab keeps ${JSON.stringify(Object.keys(kept.request ?? {}))} of the request: the account, the value and when it runs out were to be all`);
    check(kept.request.account === PRODUCER && /^[A-Za-z0-9_-]{43}$/.test(kept.request.state) && kept.request.expires > Date.now() && kept.request.expires <= Date.now() + 10 * 60 * 1000, `the request the tab keeps: ${JSON.stringify(kept.request).slice(0, 200)}`);
    // (The fault: the admin's touch, or anything of it, left where a script or another tab's page can read it.)
    const all = JSON.stringify([kept.session, kept.local]);
    check(!/"(touch|nonce|box)\\?"/.test(all) && !/nonce|\bbox\b/i.test(JSON.stringify(Object.keys({ ...kept.session, ...kept.local }))), `the page's storage holds something of a touch: ${all.slice(0, 300)}`);
    return kept.request.state;
};
/**
 * "Take" pressed on the dashboard's banner, with the tab kept from the sign-in page: the node is given the request
 * with the admin's touch and answers 204 with nothing; the tab keeps the request. The request's value.
 */
const takeKept = async () => {
    await page.goto(`${ADMIN}/#/dashboard`);
    await page.reload();
    await page.waitForSelector(BANNER_TAKE, { timeout: T });
    await page.evaluate(() => window.sessionStorage.removeItem("x-admin.handover-request"));
    const begun = page.waitForResponse((r) => new URL(r.url()).pathname === "/handover/begin" && r.request().method() === "POST", { timeout: T });
    await page.click(BANNER_TAKE);
    const reply = await begun;
    const sent = JSON.parse(reply.request().postData() ?? "{}");
    check(reply.status() === 204 && (await reply.text().catch(() => "")) === "", `the node answered ${reply.status()} to the request: ${(await reply.text().catch(() => "")).slice(0, 200)}`);
    // (What the node is sent: the account, the value and the touch; nothing else.)
    check(Object.keys(sent).sort().join() === "account,state,touch" && Object.keys(sent.touch ?? {}).sort().join() === "box,nonce", `the page sent the node ${JSON.stringify(Object.keys(sent))}`);
    await page.waitForFunction(() => JSON.parse(window.sessionStorage.getItem("x-admin.handover-request") ?? "null")?.state, null, { timeout: T });
    const state = await keptInTab();
    check(state === sent.state, "the value the tab keeps is not the one the node was sent");
    return state;
};
/** A key's short id, worked out here apart from the pages: SHA-256 over the DER bytes, 8 hex characters in two groups. */
const shortIdOf = (hex) => createHash("sha256").update(Buffer.from(hex, "hex")).digest("hex").slice(0, 8).replace(/^(....)/, "$1 ");
/** The chain's key record of the producer's account, as the key service says it. */
const keyRecord = async () => {
    const reply = await one.askChain(`auth-sig.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ account(name: "${PRODUCER}") { owner { key seq } active { key seq } } }` });
    // (An answer that is no answer is not "no record": the step fails with what the chain said.)
    check(reply.status === 200 && JSON.parse(reply.text).data, `the key service answered ${reply.status}: ${reply.text.slice(0, 200)}`);
    return JSON.parse(reply.text).data.account ?? null;
};
const BANNER_TAKE = '[data-testid="producer-take-banner"] [data-testid="producer-take"]';
/** The hand-over's own page, as it stands (`handoverPageOf`). */
const handoverPage = (of = page) => handoverPageOf(of, T);

if (BRANCHES) {
    await step(p, `ONE WAY ONLY: Setup, Sign-up's "Producer account" says the node holds ${PRODUCER} and offers the one button "Take ${PRODUCER} with your passkey"; there is no field to paste keys into, and nothing else to press`, async () => {
        // (The fault: a second way to set the account's keys, by text pasted into the page, with no proof that
        // anybody holds them and a transaction the page builds itself.)
        const standing = await one.producerStanding();
        check(standing.standing === "held", `the account is "${standing.standing}"`);
        const panel = page.locator('[data-testid="producer-account"]');
        const buttons = await panel.locator("button").evaluateAll((all) => all.map((b) => b.textContent.replace(/\s+/g, " ").trim()));
        check(buttons.join("|") === `Take ${PRODUCER} with your passkey`, `the panel's buttons: ${buttons.map((b) => `"${b}"`).join(", ") || "none"}`);
        check((await panel.locator("textarea, input, [data-testid='producer-keys'], [data-testid='producer-hand-over']").count()) === 0, "the panel has a field or another control");
        check(!/paste|copy the block/i.test(await panel.innerText()), "the panel still speaks of pasting");
        return `${standing.said}; one button: "${buttons[0]}"`;
    });

    await step(p, `A RETURN THAT IS NOT THE ANSWER TO THIS TAB'S OWN REQUEST, WHOLE AND EXACT, DOES NOTHING: it comes to a page that says "${NOT_ASKED_HERE}" (one key given for both: "${SAME_KEY_TWICE}") and the account stays the node's: keys of another kind, keys for another account, a value nobody registered, no value; and this tab's own value in a browser with no admin session`, async () => {
        // (Nobody compares short ids before the keys are set: the page finishes by itself. So everything but the one
        // return is refused. The faults: keys a link carries set on the account; a request used by another browser.)
        // (The tab is still kept from the sign-in page here, as in part 1: a press of Take registers a request, takes
        // the admin's touch, and the tab stays.)
        const ask = takeKept;
        const chain = await chainId();
        /** A return's link for this tab's value: true keys with true proofs, but for what `change` makes of the block. */
        const linkOf = (state, change = (b) => b, account = PRODUCER) => `${ADMIN}/#keys=${encodeURIComponent(JSON.stringify(change(JSON.parse(provenBlock(chain, account, state, heldKey(), heldKey())))))}&state=${state}`;
        const refused = async (link, how, of = page, words = NOT_ASKED_HERE) => {
            await of.goto("about:blank");
            await of.goto(link);
            await of.waitForSelector(HANDOVER, { timeout: T });
            await of.waitForTimeout(1500);
            const at = await handoverPage(of);
            check(at.phase === "refused" && at.title === "Nothing was done" && at.refused === words && at.owner === "" && at.active === "", `${how}: the page is "${at.phase}" and says "${at.title}": "${at.refused}" ${at.owner}`);
            check(of.url() === `${ADMIN}/#/handover`, `${how}: the address bar: ${of.url().slice(0, 160)}`);
            const record = await keyRecord();
            check(record === null, `${how}: a key now controls ${PRODUCER}: ${JSON.stringify(record).slice(0, 160)}`);
        };
        const did = [];
        await refused(linkOf(await ask(), (b) => ({ ...b, owner: { key: madeKey("secp384r1"), seq: "0" } })), "this tab's value, with a key of a curve the chain does not verify");
        await refused(linkOf(await ask(), (b) => ({ ...b, owner: { key: madeKey(), seq: "0" } })), "this tab's value, with a key of the chain's other curve");
        did.push("a key of another kind");
        await refused(linkOf(await ask(), (b) => ({ ...b, active: b.owner, proof: { owner: b.proof.owner, active: b.proof.owner } })), "this tab's value, with one key given twice", page, SAME_KEY_TWICE);
        // (The fault: that return told "This link did not come from a request made on this page", which is not true of it.)
        did.push("one key twice");
        await refused(linkOf(await ask(), (b) => ({ account: b.account, owner: b.owner, active: b.active })), "this tab's value, with keys and no proof");
        await refused(linkOf(await ask(), (b) => ({ ...b, proof: { ...b.proof, owner: b.proof.owner.slice(2) } })), "this tab's value, with a proof one byte short");
        did.push("no proof", "a proof one byte short");
        await refused(linkOf(await ask(), (b) => b, "alice"), "this tab's value, with keys for another account");
        did.push("keys for another account");
        await refused(linkOf("A".repeat(43)), "a value nobody registered");
        await refused(`${ADMIN}/#keys=${encodeURIComponent(provenBlock(chain, PRODUCER, "A".repeat(43), heldKey(), heldKey()))}`, "no value");
        did.push("a value nobody registered", "no value");
        // IN A BROWSER WITH NO ADMIN SESSION this tab's own, still unused value is nothing: the admin page asks who it is.
        const state = await ask();
        await v.page.goto(linkOf(state));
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

    await step(p, `KEYS COME BACK WITH THIS TAB'S OWN VALUE AND NOBODY SHOWED THEY HOLD THEM (each key's proof is the other's; then proofs made for another request): THE NODE refuses, the page says so in the node's words with ONE button, the passkey is not asked for, and the account stays the node's`, async () => {
        // (The faults: an account set under keys a link carries and nobody holds; a proof made once, for anything,
        // good for this request; a refusal that drops the person back among the settings.)
        const { PRIMARY } = makeUnprompted({ page, root, PRODUCER, shots, touched: () => W.touched, stuck });
        const chain = await chainId();
        const take = takeKept;
        const said = [];
        for (const [how, blockFor] of [
            ["each key's proof is the other's", (state, owner, active) => provenBlock(chain, PRODUCER, state, owner, active, { owner: active, active: owner })],
            ["proofs made for another request", (state, owner, active) => JSON.stringify({ ...JSON.parse(provenBlock(chain, PRODUCER, state, owner, active)), proof: JSON.parse(provenBlock(chain, PRODUCER, "B".repeat(43), owner, active)).proof })],
            ["proofs made for another network", (state, owner, active) => provenBlock("00".repeat(32), PRODUCER, state, owner, active)],
        ]) {
            const state = await take();
            const before = { ...W.touched };
            await page.goto("about:blank");
            await page.goto(`${ADMIN}/#keys=${encodeURIComponent(blockFor(state, heldKey(), heldKey()))}&state=${state}`);
            await page.waitForSelector(`${HANDOVER}[data-phase="failed"]`, { timeout: T }).catch(async () => {
                throw new Error(`${how}: the page is "${(await handoverPage()).phase}" and says "${(await page.locator(HANDOVER).innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 200)}"; the tab's log: ${p.log.slice(-8).join(" | ")}`);
            });
            const at = { title: (await handoverPage()).title, said: (await page.locator('[data-testid="handover-said"]').innerText()).trim() };
            check(at.title === `${PRODUCER} was not handed over` && /^The (owner|active) key was not taken: the proof does not show that the key is held\.$/.test(at.said), `${how}: the page says "${at.title}": "${at.said}"`);
            const found = await page.evaluate(PRIMARY.admin);
            check(found.length === 1 && found[0].label === "Hand over", `${how}: the page's primary buttons: ${found.map((f) => `"${f.label}"`).join(", ") || "none"}`);
            check(page.url() === `${ADMIN}/#/handover`, `${how}: the tab is at ${page.url()}`);
            check(W.touched.get === before.get, `${how}: the passkey was asked for at the return`);
            check((await keyRecord()) === null, `${how}: a key now controls ${PRODUCER}`);
            said.push(`${how}: "${at.said}"`);
        }
        await shot("C-refused-proof");
        // "CANCEL", under the one button: the admin is at the dashboard, where the account can be taken again; the
        // tab keeps nothing of the hand-over; and a load of the hand-over's page offers no keys.
        // (The fault: keys that came back left in the tab after the admin said to stop.)
        check((await page.evaluate(() => Object.keys(window.sessionStorage).filter((k) => k.startsWith("x-admin.handover")))).join() === "x-admin.handover-returned", "the tab did not keep the keys that came back while the page offered the one press");
        await page.click('[data-testid="handover-cancel"]');
        await page.waitForSelector(BANNER_TAKE, { timeout: T });
        check(page.url() === `${ADMIN}/#/dashboard`, `after Cancel the tab is at ${page.url()}`);
        check((await page.evaluate(() => Object.keys(window.sessionStorage).filter((k) => k.startsWith("x-admin.handover")))).length === 0, "after Cancel the tab still keeps something of the hand-over");
        await page.goto(`${ADMIN}/#/handover`);
        await page.reload();
        await page.waitForSelector(BANNER_TAKE, { timeout: T });
        check(!(await seen(HANDOVER)), "after Cancel a load of the hand-over's page still shows it");
        said.push("Cancel: the dashboard, nothing kept");
        const standing = await one.producerStanding();
        check(standing.standing === "held", `after them the account is "${standing.standing}"`);
        return `${said.join("; ")}; the account is still held by the node`;
    });

    await step(p, `THE RETURN COMES WHEN THE ADMIN'S CONSENT IS NO LONGER GOOD (it is good for ten minutes and for one signature; here it was used): a page with ONE button, "Hand over", and nothing sent by itself; pressed, the passkey is touched and THE HAND-OVER FAILS (the chain refuses a transaction that reached it too late): a page that says so in plain words with ONE button, "Hand over"; THE TAB LOADED AGAIN is on the same page with the same keys and the one button; pressed, the passkey is touched again and the account is handed over to the keys that came back; THE ANSWER TO THAT PUSH IS LOST, and the page, having asked the chain, says "${PRODUCER} is yours." all the same, with no third touch`, async () => {
        // (The faults: a return that finds no consent and leaves the person among the settings, or asks them to
        // begin again from Take and make the keys again; a failure that cannot be tried again; anything of the
        // admin's touch kept in the tab between the presses.)
        const { PRIMARY } = makeUnprompted({ page, root, PRODUCER, shots, touched: () => W.touched, stuck });
        const one_button = async (label, phase) => {
            await page.waitForSelector(`${HANDOVER}[data-phase="${phase}"]`, { timeout: 90000 });
            const found = await page.evaluate(PRIMARY.admin);
            check(found.length === 1 && found[0].label === label, `the "${phase}" page has the primary buttons ${found.map((f) => `"${f.label}"`).join(", ") || "none"}: "${label}" alone was to be there`);
            const box = await page.locator(`[data-walk-primary="${found[0].mark}"]`).first().boundingBox();
            const { width, height } = page.viewportSize();
            check(box && box.y >= 0 && box.y + box.height <= height && box.x >= 0 && box.x + box.width <= width, `"${label}" is not on the screen: ${JSON.stringify(box)}`);
            return box;
        };
        const chain = await chainId();
        // (Take, with the tab kept from the sign-in page: the admin's touch goes to the node; the tab keeps the request.)
        const state = await takeKept();
        const owner = heldKey(), active = heldKey();
        const block = provenBlock(chain, PRODUCER, state, owner, active);
        // THE CONSENT IS USED UP BEFORE THE RETURN ARRIVES: the node is asked once for the signature, by this admin
        // session, and what it signs is thrown away (never sent to the chain; it is good for a few seconds). The
        // node answers a consent that ran out after its ten minutes with the same answer (x-admin's own test).
        const used = await page.evaluate(async (body) => (await fetch("/handover/complete", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).status, { state, block: JSON.parse(block) });
        check(used === 200, `the node answered ${used} to the one signature of the consent`);
        await page.waitForTimeout(10000);
        check((await keyRecord()) === null, "the signature that was thrown away set keys");
        const before = { ...W.touched };
        await page.goto("about:blank");
        await page.goto(`${ADMIN}/#keys=${encodeURIComponent(block)}&state=${state}`);
        let box = await one_button("Hand over", "ready");
        const ready = await handoverPage();
        check(ready.title === `${PRODUCER}'s passkey is ready` && ready.owner === `owner: ${shortIdOf(owner.key)}` && ready.active === `active: ${shortIdOf(active.key)}`, `the page says "${ready.title}" with "${ready.owner}"`);
        check(W.touched.get === before.get && (await keyRecord()) === null, "the return whose consent was used asked for the passkey or sent something by itself");
        check(page.url() === `${ADMIN}/#/handover`, `the tab is at ${page.url()}`);
        await shot("C-ready-hand-over");
        // THE FIRST TRY FAILS AT THE CHAIN: the signed transaction is held back on its way for longer than it is
        // good for, once, and then sent as it is.
        let held = 0;
        const holdOnce = async (route) => {
            if (route.request().method() !== "POST" || held) return route.fallback();
            held = Date.now();
            await new Promise((r) => setTimeout(r, 20000));
            return route.fallback();
        };
        await p.context.route((url) => url.pathname === "/push_transaction", holdOnce);
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        box = await one_button("Hand over", "failed");
        const failed = { title: (await handoverPage()).title, said: (await page.locator('[data-testid="handover-said"]').innerText()).trim() };
        check(held > 0, "the walk did not hold a transaction back");
        check(failed.title === `${PRODUCER} was not handed over` && failed.said !== "" && (await keyRecord()) === null, `the page says "${failed.title}": "${failed.said}"`);
        check(page.url() === `${ADMIN}/#/handover`, `after the failure the tab is at ${page.url()}`);
        check(W.touched.get - before.get === 1, `the passkey was asked for ${W.touched.get - before.get} times for the first try`);
        // (Nothing of either touch is in the tab. What it keeps until the hand-over is done: the block that came back.)
        const stored = await page.evaluate(() => ({ all: JSON.stringify([{ ...window.sessionStorage }, { ...window.localStorage }]), mine: Object.keys(window.sessionStorage).filter((k) => k.startsWith("x-admin.handover")), back: JSON.parse(window.sessionStorage.getItem("x-admin.handover-returned") ?? "null") }));
        check(!/"(touch|nonce|box)\\?"/.test(stored.all), `the page's storage after the failed try: ${stored.all.slice(0, 300)}`);
        check(stored.mine.join() === "x-admin.handover-returned" && Object.keys(stored.back ?? {}).sort().join() === "account,expires,state,text" && stored.back.text === block && stored.back.state === state, `what the tab keeps of the hand-over after the failed try: ${JSON.stringify(stored.mine)} ${JSON.stringify(Object.keys(stored.back ?? {}))}`);
        await shot("C-failed-hand-over");
        // THE TAB IS LOADED AGAIN before the hand-over went through: the same page, the same keys, ONE button; not
        // the dashboard or the settings, and nothing sent or asked for by itself.
        // (The fault: a person whose push failed and whose tab was reloaded sent back to begin from "Take".)
        await page.reload();
        box = await one_button("Hand over", "ready");
        const again = await handoverPage();
        check(page.url() === `${ADMIN}/#/handover` && again.title === `${PRODUCER}'s passkey is ready` && again.owner === `owner: ${shortIdOf(owner.key)}` && again.active === `active: ${shortIdOf(active.key)}`, `loaded again, the tab is at ${page.url()} and the page shows "${again.owner}; ${again.active}"`);
        check(W.touched.get - before.get === 1 && (await keyRecord()) === null, "the tab loaded again asked for the passkey or sent something by itself");
        // THE PUSH IS APPLIED AND THE PAGE IS TOLD IT FAILED: the answer to the push is taken away, once, after the
        // node gave it. The page asks the chain, finds the account on exactly the keys that came back, and ends on
        // "is yours" with no further touch and no second transaction.
        // (The fault: "was not handed over" said after a success, and a "Hand over" that spends another touch on a
        // transaction the chain can only refuse.)
        await page.evaluate(() => {
            const real = window.fetch;
            window.fetch = async (input, init) => {
                const reply = await real(input, init);
                const address = new URL(String(input?.url ?? input), window.location.href);
                if (address.pathname !== "/push_transaction" || window.__answerTaken) return reply;
                window.__answerTaken = reply.status;
                throw new TypeError("Failed to fetch");
            };
        });
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        await page.waitForSelector(`${HANDOVER}[data-phase="done"], ${HANDOVER}[data-phase="failed"]`, { timeout: T });
        const taken = await page.evaluate(() => window.__answerTaken);
        check(taken === 200, `the walk did not take the push's answer away (the node answered ${taken})`);
        const ended = await handoverPage();
        check(ended.phase === "done" && ended.title === `${PRODUCER} is yours.`, `after a push that was applied and whose answer was lost, the page is "${ended.phase}" and says "${ended.title}": ${await textNow(page, '[data-testid="handover-said"]')}`);
        check((await page.evaluate(() => Object.keys(window.sessionStorage).filter((k) => k.startsWith("x-admin.handover")))).length === 0, "the tab still keeps something of the hand-over after it is done");
        await p.context.unroute((url) => url.pathname === "/push_transaction", holdOnce).catch(() => undefined);
        const done_ = await handoverPage();
        // (The page has read the keys from the chain already; the walk's own reading, a moment later, is asked for a
        // few seconds, and what it first said is kept.)
        let record = await keyRecord();
        const first = record === null ? "at first the key service said the account has no record; " : "";
        for (let i = 0; i < 20 && record === null; i += 1) (await page.waitForTimeout(500)), (record = await keyRecord());
        if (first) console.log(`     ${first}it had one ${record ? "within ten seconds" : "at no time"}`);
        const derOf = (pem) => Buffer.from(String(pem).replace(/-----[^-]+-----|\s/g, ""), "base64").toString("hex");
        check(done_.title === `${PRODUCER} is yours.` && record && derOf(record.owner.key) === owner.key && derOf(record.active.key) === active.key, `the page says "${done_.title}"; the chain's keys: ${JSON.stringify(record).slice(0, 160)}`);
        // (One touch for each press of "Hand over": the one that failed, and the one that went through.)
        check(W.touched.get - before.get === 2, `the passkey was asked for ${W.touched.get - before.get} times for the two tries`);
        const found = await page.evaluate(PRIMARY.admin);
        check(found.length === 1 && found[0].label === `Open Home as ${PRODUCER}`, `the Done page's primary buttons: ${found.map((f) => f.label).join(", ")}`);
        return `"${ready.title}": "Hand over"; "${failed.title}": "${failed.said}": "Hand over"; loaded again: "${again.title}": "Hand over"; "${done_.title}"; the chain has the keys that came back`;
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
    // WHAT THE ADMIN PAGE KEPT OF THE REQUEST: the account, the value and when it runs out, written once, and
    // nothing of the admin's touch in anything it wrote to its storage on the whole path.
    // (The fault: the touch, or the nonce and box it is, kept in the tab for the return: whatever read the tab's
    // storage in those minutes could have had the node's vault act once.)
    const requests = atEnd.stored.filter((w) => w.key === "x-admin.handover-request");
    check(requests.length === 1, `the admin page wrote its request ${requests.length} times`);
    const kept = JSON.parse(requests[0].value);
    check(Object.keys(kept).sort().join() === "account,expires,state" && kept.account === PRODUCER && kept.state === new URL(walked.entered).searchParams.get("state"), `the admin page kept ${JSON.stringify(Object.keys(kept))} of its request`);
    check(!atEnd.stored.some((w) => /nonce|touch|"box"/i.test(w.key) || /"(touch|nonce|box)\\?"/.test(JSON.stringify(w.value))), `the admin page wrote something of a touch to its storage: ${JSON.stringify(atEnd.stored.map((w) => w.key))}`);
    // THE RETURN CARRIES A PROOF FOR EACH KEY, and the node took the keys on it.
    check(/^[0-9a-f]{128}$/.test(block.proof?.owner ?? "") && /^[0-9a-f]{128}$/.test(block.proof?.active ?? ""), `the block that came back carries the proof ${JSON.stringify(block.proof).slice(0, 80)}`);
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
    // THE NAVIGATIONS FROM "Take" TO HOME, COUNTED (held to nothing yet): under each press, what the tab did in
    // order; a whole document loaded, or a change within the document; the milliseconds since the one before.
    {
        const presses = walked.presses;
        const from = presses[0].when;
        const rows = atEnd.events.filter((e) => e.when >= from);
        let last = from;
        const table = presses.map((press, i) => {
            const until = presses[i + 1]?.when ?? atEnd.ended;
            let first = true;
            const mine = rows.filter((e) => e.when >= press.when && e.when < until).map((e, n) => {
                const row = { n: n + 1, what: e.what === "document" ? "FULL document" : e.what === "within" ? "same document" : e.what === "load" ? "(load event)" : "frame document", at: e.at ?? "", by: e.what === "load" ? "" : first && e.what !== "frame" ? `"${press.label}"` : "by itself", ms: e.when - last };
                if (e.what === "document" || e.what === "within") first = false;
                last = e.when;
                return row;
            });
            return { press: press.label, on: press.on, tookMs: until - press.when, rows: mine };
        });
        const full = rows.filter((e) => e.what === "document");
        walked.loads = { fullDocuments: full.length, sameDocument: rows.filter((e) => e.what === "within").length, frameDocuments: rows.filter((e) => e.what === "frame").length, wallMs: atEnd.ended - from, table };
        console.log(`     NAVIGATIONS FROM "Take" TO HOME (counted, held to nothing): ${full.length} full documents, ${walked.loads.sameDocument} changes within a document, ${walked.loads.frameDocuments} documents in frames, ${walked.loads.wallMs} ms`);
        for (const t of table) {
            console.log(`       after "${t.press}" (${t.on}; ${t.tookMs} ms to the next press or the end):`);
            for (const r of t.rows) console.log(`         ${String(r.n).padStart(2)}. ${r.what.padEnd(14)} ${r.at.padEnd(64)} ${r.by.padEnd(34)} +${r.ms} ms`);
        }
        // HELD: after "Make a passkey" the tab loads THREE whole documents and no more: the Vault's page, the sign-in
        // page ONCE, the admin page. (The fault: the sign-in page going to its own step by an address, a second load
        // of it in a row that shows nothing new.)
        const made = (table.find((t) => t.press === `Make a passkey for ${PRODUCER}`)?.rows ?? []).filter((r) => r.what === "FULL document").map((r) => r.at.replace(/[?#].*$/, ""));
        check(JSON.stringify(made) === JSON.stringify([`vault.${root}/passkey.html`, `supervisor.${root}/sign-in.html`, `x-admin.${root}/`]), `after "Make a passkey for ${PRODUCER}" the tab loaded ${made.length} whole documents: ${made.join(" | ")}`);
    }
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
    // (A request is registered with a touch of the admin's passkey, which the node spends there. The walk has the
    // admin page take one as it does for a service secret, and takes it off that request on its way: the secret's
    // change is never sent.)
    let touch;
    const takeTouch = async (route) => {
        touch = JSON.parse(route.request().postData() ?? "{}").touch;
        await route.fulfill({ status: 503, contentType: "application/json", body: JSON.stringify({ error: "not sent: the walk took the touch" }) });
    };
    await p.context.route((url) => url.pathname === "/vault/set-secret", takeTouch);
    await page.goto(`${ADMIN}/#/configuration`);
    await page.getByRole("tab", { name: "Service secrets", exact: true }).click({ timeout: T });
    await page.click('[data-testid="secret-add"]', { timeout: T });
    await page.fill('[data-testid="secret-name"]', "x-signup.walk");
    await page.fill('[data-testid="secret-value"]', "never-sent");
    await page.click('[data-testid="secret-save"]');
    await page.waitForSelector('[data-testid="secret-said"]', { timeout: T });
    await page.keyboard.press("Escape");
    await p.context.unroute((url) => url.pathname === "/vault/set-secret", takeTouch).catch(() => undefined);
    check(touch && typeof touch.nonce === "string" && typeof touch.box === "string", "the walk got no touch of the admin's passkey");
    // WITHOUT A TOUCH the node registers nothing. (The fault: a request, and the node's consent to sign for it, begun by the session alone.)
    const bare = await page.evaluate(async (body) => (await fetch("/handover/begin", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).status, { account: PRODUCER, state });
    check(bare === 400, `the node answered ${bare} to a request with no touch`);
    const begun = await page.evaluate(async (body) => (await fetch("/handover/begin", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).status, { account: PRODUCER, state, touch });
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

// ANOTHER WALK THAT GOES ON FROM HERE, in the producer's own browser, signed in to Home as the producer: a script
// that set `globalThis.walkOnAsProducer` before it loaded this one (packages/user/Config/ui/e2e/install-package.mjs)
// is called with this walk's tools. Its steps count with this walk's.
if (typeof globalThis.walkOnAsProducer === "function") {
    const lib = await import("./lib.mjs");
    await globalThis.walkOnAsProducer({ p, page, W, one, lib, root, host, PRODUCER, handOff, stuck, shot, passkeys, build, chainDir });
}

// AFTER_HANDOVER=1: WHAT A PERSON CAN STILL DO FOR SIGN-UP ONCE THE PRODUCER'S ACCOUNT IS THEIRS (the order a person
// took on a live network: the account first, the gift after). Each step SAYS WHAT IT FOUND; it fails only where
// something a person is offered does not do what its page says.
if (process.env.AFTER_HANDOVER === "1") {
    const { signUpAtWww, rand } = await import("./lib.mjs");
    const inviterSays = async () => JSON.parse((await one.pageAskNode("x-signup", "/inviter")).text);
    const statusSays = async () => JSON.parse((await one.ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
    const fundsLine = async () => {
        await page.goto(`${ADMIN}/#/configuration`);
        await page.getByRole("tab", { name: "Sign-up", exact: true }).click({ timeout: T });
        return (await page.locator('[data-testid="signup-funds"]').innerText({ timeout: T })).replace(/\s+/g, " ").trim();
    };
    const found = {};

    await step(p, `(a) AFTER THE HAND-OVER, at the admin page, Setup, Sign-up: "Gift to each new account" set to 10000 and "Save sign-up settings" pressed: saved with the admin's session alone (no passkey, nothing signed as ${PRODUCER}); the sign-up service's status after`, async () => {
        found.before = { line: await fundsLine(), inviter: await inviterSays(), status: await statusSays() };
        const touchesBefore = { ...W.touched };
        const pushes = [];
        const pushed = (r) => r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction") && pushes.push(r.url());
        page.on("request", pushed);
        await page.fill('[data-testid="signup-gift"]', "10000");
        await page.click('[data-testid="signup-save"]');
        const said = (await page.locator('[data-testid="signup-said"]').innerText({ timeout: T })).trim();
        await page.waitForTimeout(1500);
        page.off("request", pushed);
        found.saved = { said, touches: { create: W.touched.create - touchesBefore.create, get: W.touched.get - touchesBefore.get }, pushes: pushes.length };
        check(said === "Saved.", `the page said: "${said}"`);
        check(found.saved.touches.get === 0 && found.saved.touches.create === 0 && pushes.length === 0, `saving asked for the passkey ${found.saved.touches.get} time(s) and sent ${pushes.length} transaction(s)`);
        const config = JSON.parse((await one.pageAskNode("x-signup", "/config")).text);
        check(Number(config.gift) === 10000, `the node's setting after the save: gift ${config.gift}`);
        found.afterGift = { line: await fundsLine(), inviter: await inviterSays(), status: await statusSays() };
        return `"${said}", no passkey, no transaction; the node's gift is ${config.gift}; GET x-signup/status: ${JSON.stringify(found.afterGift.status).slice(0, 500)}; the tab's line was "${found.before.line}" and is "${found.afterGift.line}"; one invitation now takes ${found.afterGift.inviter.invite_cost} (was ${found.before.inviter.invite_cost})`;
    });

    await step(p, `(b) FUNDING IT, as ${PRODUCER} in Home's Wallet: "Send" 30000 to the sign-up account; what the sign-up account then holds, as the node reads it, and what the Sign-up tab's line says`, async () => {
        const account = found.afterGift.inviter.account;
        await page.goto(`${HOME}/@tokens/`);
        let wallet;
        for (const end = Date.now() + 90000; ; ) {
            wallet = frameOf(page, "tokens");
            if (wallet && (await wallet.locator('main [data-testid="token-row"]').first().isVisible().catch(() => false))) break;
            if (Date.now() > end) await stuck(`${PRODUCER}'s wallet did not come up in Home`, []);
            await page.waitForTimeout(300);
        }
        check((await page.evaluate(() => window.__home?.account)) === PRODUCER, `the dock is not ${PRODUCER}'s`);
        const holds = (await wallet.locator('main [data-testid="token-row"]').first().innerText()).replace(/\s+/g, " ").trim();
        const pushes = [];
        p.context.on("response", async (response) => {
            if (response.request().method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
            const entry = { status: response.status(), text: "" };
            pushes.push(entry);
            entry.text = await response.text().catch(() => "");
        });
        await wallet.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
        await wallet.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
        await wallet.fill("#send-to", account);
        await wallet.fill("#send-amount", "30000");
        await wallet.fill("#send-memo", "for sign-up to give");
        await wallet.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        // (The Wallet's last word on it: "Sent", or "Could not send" and why.)
        const last = wallet.locator("[data-sonner-toast]").filter({ hasText: /Sent|Could not send/ }).first();
        await last.waitFor({ timeout: T });
        const toast = (await last.innerText()).replace(/\s+/g, " ").trim();
        const pushed = pushes.map((x) => `${x.status} ${x.text.replace(/\s+/g, " ").slice(0, 160)}`);
        // (The node's own services are asked from the admin page, which is where their token is good.)
        await page.goto(`${ADMIN}/#/dashboard`);
        await page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
        const was = found.afterGift.inviter;
        const landed = async (ms) => {
            let now = await inviterSays();
            for (const end = Date.now() + ms; Date.now() < end && now.balance === was.balance; ) {
                await page.waitForTimeout(500);
                now = await inviterSays();
            }
            return now;
        };
        let now = await landed(20000);
        const byItself = Number(now.balance) - Number(was.balance) === 30000;
        let accepted = "";
        if (!byItself) {
            // NOT IN ITS BALANCE BY ITSELF: the Sign-up tab's own button for it, "Accept the network's token" (the
            // sign-up account's own act, which this node signs with the account's key: no passkey).
            const touchesBefore = { ...W.touched };
            await fundsLine();
            await page.click('[data-testid="signup-accept"]');
            accepted = (await page.locator('[data-testid="signup-said"]').innerText({ timeout: T })).trim();
            now = await landed(30000);
            accepted += ` (passkey asked ${W.touched.get - touchesBefore.get} time(s))`;
        }
        found.afterFund = { inviter: now, line: await fundsLine(), toast, producerHeld: holds, byItself, accepted, pushed };
        check(toast.startsWith("Sent"), `the Wallet said "${toast}"; its pushes: ${pushed.join(" | ")}`);
        check(Number(now.balance) - Number(was.balance) === 30000, `the Wallet said "${toast}"; the sign-up account's balance was ${was.balance} and is ${now.balance} ${accepted ? `after "Accept the network's token" ("${accepted}")` : ""}: not 30000 more (deposit ${was.deposit} -> ${now.deposit}, fuel ${was.fuel} -> ${now.fuel}); the Wallet's pushes: ${pushed.join(" | ")}`);
        return `${PRODUCER}'s wallet (${holds}): Wallet, Send, to ${account}, 30000, "Send": "${toast}"; ${byItself ? "it was in the sign-up account's balance by itself" : `it was NOT in the balance by itself; at Setup, Sign-up, "Accept the network's token": "${accepted}", and then it was`}; the sign-up account: balance ${was.balance} -> ${now.balance}, deposit ${was.deposit} -> ${now.deposit}, fuel ${was.fuel} -> ${now.fuel}, one invitation takes ${now.invite_cost}, covers ${was.covers} -> ${now.covers}; the tab's line: "${found.afterFund.line}"`;
    });

    await step(p, "(c) A NEW PERSON SIGNS UP (the development sign-in stands for a provider) and their wallet shows the gift: 10,000", async () => {
        const n = await person();
        const name = `n${rand()}pw`;
        const made = found.afterFund.inviter.made_total;
        await signUpAtWww(n, name);
        await n.page.goto(`${HOME}/@tokens/`);
        let amount = "";
        for (const end = Date.now() + 90000; Date.now() < end; ) {
            const frame = frameOf(n.page, "tokens");
            amount = frame ? (await frame.locator('main [data-testid="token-row"] [data-testid="token-amount"]').first().innerText().catch(() => "")).trim() : "";
            if (amount === "10,000.0000") break;
            await n.page.waitForTimeout(500);
        }
        const after = await inviterSays();
        found.afterSignup = { name, amount, inviter: after };
        check(amount === "10,000.0000", `${name}'s wallet shows "${amount}": the gift was to be 10,000.0000`);
        check(after.made_total === made + 1, `the sign-up service made ${after.made_total - made} invitations for it`);
        return `${name} signed up and holds ${amount}; the sign-up account: balance ${found.afterFund.inviter.balance} -> ${after.balance}, fuel ${found.afterFund.inviter.fuel} -> ${after.fuel}, covers ${found.afterFund.inviter.covers} -> ${after.covers}; the tab's line: "${await fundsLine()}"`;
    });
    console.log(`     AFTER THE HAND-OVER, what was found:\n${JSON.stringify(found, null, 2).split("\n").map((l) => `       ${l}`).join("\n")}`);
}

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
