// THE ROLES DEMO, WALKED: the cast of tools/landing/roles-demo-setup.sh in headless browsers, on a live chain.
//
//     node roles-demo-walk.mjs <https port>
//       PSIBASE_HOST, PSIBASE_CA      as Home's walks (lib.mjs)
//       DEMO_DIR                      the demo chain's directory: keys/<name>.pem, psibase.sh, clpsi.sh
//       PACK                          the packer (packages/system/MultiAuth/client-plugin/examples/pack_story), built
//       BOARD                         where the pictures and the story page go (default: SHOTS of lib.mjs)
//
// Run from a directory that holds Home's walk library (packages/user/Home/ui/e2e/lib.mjs), cast.mjs and
// playwright-core. Each person signs in at the real sign-in page with their scratch key file ("Sign in with a key
// file"); nothing is signed outside the browser's vault except where a step says "command line".
//
// PART 1, all of it through Home and the pages: larimerllc (2 of alice, bob, carol) gets a name.
//   alice enters larimerllc in Home, saves its Profile; Home unwinds the send through auth-multi's plugin, which asks
//   on its own page why; alice's own signed transaction is the proposal. bob finds it under Waiting, presses
//   "Approve and send": ONE transaction of his own, his approval and with it the send, which he pays for.
// PART 3, two rungs, all of it in the browsers: alice, as larimerllc, as a member of tradeunion, saves tradeunion's
//   Profile. Home unwinds it through union-vote's plugin (its page asks for the motion's title) and then through
//   auth-multi's (why): ONE transaction signed by alice, the proposal at larimerllc to open the motion. bob approves
//   and sends; dave votes and sends; tradeunion has its name. (The payment of part 2 would go the same way from the
//   Wallet, which does not open for a role account yet.)
// PART 5, the same service on both rungs: lholdings (2 of larimerllc and carol). carol proposes its name; alice, as
//   larimerllc, presses "Approve and send" on lholdings' page (larimerllc's approval is the last it needs): ONE
//   proposal at larimerllc, its approval at lholdings and with it the send. bob approves and sends at larimerllc:
//   in his one transaction larimerllc approves lholdings' proposal and sends it (larimerllc is a member of lholdings,
//   and a member who may propose or approve may send). lholdings has its name; nobody comes back to press "Send".
// PART 2, the owner's story: tradeunion (a union that votes) pays the printer 500 psi, carried by larimerllc's vote.
//   dave's motion is pushed from the command line (a payment is moved from the Wallet opened as tradeunion, and the
//   Wallet does not open for a role account yet: the one step of the walk that is not pressed on a page);
//   everything after it is pressed on the pages: alice, acting as
//   larimerllc, presses "Vote yes" on the union's page and auth-multi asks why; bob approves and sends (32 of 60);
//   dave presses "Send it now" (tradeunion's own send, no signature); the printer is paid, once.
//
// Every step is held to the CHAIN (read from the command line as one of the cast), not to what the page says.
// Pictures: BOARD/social-rolesdemo-<nn>-<step>.png and the story page BOARD/social-rolesdemo.html.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { HOME, castMember } from "./cast.mjs";
import { T, browser, frameOf, rand, root, shots } from "./lib.mjs";

const DEMO = process.env.DEMO_DIR ?? "/Users/dlarimer/agents/app/roles-demo";
const PACK = process.env.PACK ?? "/Users/dlarimer/agents/app/forum-build/head-target/aarch64-apple-darwin/release/examples/pack_story";
const BOARD = process.env.BOARD ?? shots;
fs.mkdirSync(BOARD, { recursive: true });

// ------------------------------------------------------------------ the chain, from the command line
const asPerson = (who, service, method, args) => JSON.parse(execFileSync(`${DEMO}/clpsi.sh`, [who, "call", service, method, JSON.stringify(args)], { encoding: "utf8" }));
const pack = (...args) => execFileSync(PACK, args, { encoding: "utf8" }).trim();
const push = (signer, action) => execFileSync(`${DEMO}/psibase.sh`, ["push", ...(signer ? ["-s", `${DEMO}/keys/${signer}.pem`] : []), "-a", `http://${root.split(":")[0]}/`, "-"], { input: JSON.stringify([action]), encoding: "utf8" });
const asks = (service, query) => JSON.parse(execFileSync("curl", ["-sS", "-m", "20", "--unix-socket", `${DEMO}/node/socket`, "-H", "Content-Type: application/graphql", "-d", query, `http://${service}.${root.split(":")[0]}/graphql`], { encoding: "utf8" })).data;
const unionAsks = (query) => asks("union-vote", query);
const open = () => asPerson("alice", "auth-multi", "proposals_of", { account: "larimerllc" });
const history = () => asPerson("alice", "auth-multi", "history", { account: "larimerllc" });
const motions = () => unionAsks('{ motionsOf(account: "tradeunion") { id title state proposer yes total passed } }').motionsOf;
const psiOf = (who) => {
    const node = asPerson(who, "tokens", "balances", { page: { first: 20 } }).edges.map((e) => e.node).find((n) => n.token.id === 1);
    return node ? Number(node.amount) + Number(node.held_for_me) : 0;
};
const until = async (what, read, ok, ms = 30000) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await read();
        if (ok(got)) return got;
        if (Date.now() > end) throw new Error(`${what}: not within ${ms / 1000} s; last read ${JSON.stringify(got).slice(0, 300)}`);
        await new Promise((r) => setTimeout(r, 700));
    }
};

/**
 * After a send in a role that became a proposal, the union's page says so as a calm notice (the host's answer of
 * the kind `proposed`): "Proposed for <name> — waiting for approval". It may not say the vote was cast, nor that
 * something failed. Answers the notice's words.
 */
const saidProposed = async (p, name) => {
    const f = await frame(p, "union-vote", async (f) => (await f.locator('#said[data-kind="proposed"]').count()) > 0, "the union's page saying the send was proposed");
    const notice = (await f.locator("#said").innerText()).trim();
    const body = await f.locator("body").innerText();
    check(new RegExp(`^Proposed for ${name}\\b.*waiting for approval`).test(notice), `the notice is "${notice}"`);
    check(!/You voted|Nothing was sent|proposed:/.test(body), `the union's page says "${/You voted[^.]*|Nothing was sent[^.]*|proposed:/.exec(body)?.[0]}" after a vote that was only proposed`);
    return notice;
};

/** After a Save in a role that became a proposal, the Profile page says so calmly, with the form kept: not as a failure. */
const profileSaidProposed = async (p) => {
    const f = await frame(p, "profiles", async (f) => /Proposed for \S+ — waiting for approval/.test(await f.locator("body").innerText()), "the Profile page saying the Save was proposed");
    const body = await text(f.locator("body"));
    check(!/Not saved|proposed:/.test(body), `the Profile page says "${/Not saved[^.]*|proposed:/.exec(body)?.[0]}" after a Save that was only proposed`);
    check((await f.locator("#display-name").count()) === 1, "the Profile page did not keep its form");
    return /Proposed for \S+ — waiting for approval/.exec(body)[0];
};
/** A thing held true: said, and the step it is in fails. */
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

// ------------------------------------------------------------------ the story page
const told = [];
let n = 0;
/** One step: done, held to the chain, pictured. `how`: "page" (pressed on a real page) or "command line". */
const step = async (p, name, title, how, fn) => {
    const nn = String(++n).padStart(2, "0");
    const file = `social-rolesdemo-${nn}-${name}.png`;
    let said, failed;
    try {
        said = await fn();
    } catch (e) {
        failed = e.message.split("\n")[0].slice(0, 500);
    }
    if (p) await p.page.screenshot({ path: `${BOARD}/${file}` }).catch(() => {});
    told.push({ nn, title, how, who: p?.name, file: p ? file : null, said, failed });
    console.log(`${failed ? "FAILED" : "ok    "} ${nn} ${title}${said ? `\n          ${said}` : ""}${failed ? `\n          ${failed}` : ""}`);
    if (failed) throw new Error(`step ${nn} failed`);
};
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const writeStory = (ended) => {
    const mark = (how) => (how === "page" ? '<span style="background:#0a7d38;color:#fff;border-radius:4px;padding:2px 8px;font-size:12px;font-weight:700">REAL · pressed on the page, signed in the browser</span>' : '<span style="background:#8a5a00;color:#fff;border-radius:4px;padding:2px 8px;font-size:12px;font-weight:700">REAL chain · pushed from the command line, not a page</span>');
    const html = `<!doctype html>
<html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Shared accounts, walked on a live chain</title></head>
<body style="font:16px/1.5 -apple-system,Segoe UI,Helvetica,Arial,sans-serif;max-width:1000px;margin:0 auto;padding:24px;color:#1b1f24;background:#fff">
<h1 style="margin:0 0 4px">Shared accounts, walked on a live chain</h1>
<p style="color:#555;margin:0 0 16px">${esc(ended)}. A live demo chain (https://home.${esc(root)}), the real Home, each person in a browser of their own.</p>
<div style="border:2px solid #0a7d38;border-radius:10px;padding:10px 16px;margin:0 0 16px;background:#f1faf4">
<b>Try it yourself</b> at <a href="https://home.${esc(root)}/">https://home.${esc(root)}</a> (this machine only; the chain is up).
<ol style="margin:6px 0 0;padding-left:22px">
<li>Press <b>Sign in</b> (or <b>Sign up / Sign in</b> at the top right). The page <b>Log in</b> opens.</li>
<li>Under <b>Username</b> type one of alice, bob, carol, dave, erin, and press <b>Log in</b>.</li>
<li><b>Checking your passkey</b> comes up. The cast have no passkey: press <b>Cancel</b> (and cancel the device's own prompt if it shows one).</li>
<li>Back on <b>Log in</b> it now says "No passkey was used. erin needs the passkey it was created with." and under the button "Is it yours? Recover it · Sign in with a key file". Press <b>Sign in with a key file</b>.</li>
<li><b>Import an account with its key</b>: type the name in the field "account name", paste the content of the person's key file into the field under it, press <b>Import</b>. Home opens as that person. The key files are <code>${esc(DEMO)}/keys/&lt;name&gt;.pem</code>; in a terminal, <code>pbcopy &lt; ${esc(DEMO)}/keys/erin.pem</code> puts erin's on the clipboard. They are scratch keys of this demo only.</li>
</ol>
<p style="margin:8px 0 0"><b>The trade union as dave or erin:</b> on Home, under Your apps, press <b>Union Vote</b>. The page lists "Your unions": <b>tradeunion</b> with your votes, and any motion waiting for your vote. Press tradeunion to open it.</p>
<p style="margin:8px 0 0"><b>As alice, through larimerllc:</b> press <b>@alice</b> at the top right and in the menu press the row <b>larimerllc</b>. The top now reads alice › larimerllc. Open the same menu again and press the row <b>tradeunion</b>: alice › larimerllc › tradeunion. Then press <b>Union Vote</b> under Your apps: it is the union's page as larimerllc sees it, 12 votes.</p>
<p style="margin:8px 0 0;color:#555">For a second person at the same time use a private window or another browser profile, as the walk does (one browser each). These clicks were made in a headless browser; the device's passkey prompt in step 3 is the one thing it does not show.</p>
</div>
<p style="margin:0 0 10px"><b>1. A company three people run.</b> Alice, Bob and Carol share the account <b>larimerllc</b>; two of the three must approve anything it does. Alice picks larimerllc from her account menu, changes its profile and presses Save. Nothing is sent: the account's own page asks her why, shows exactly what would be sent, and her answer becomes a proposal. Bob sees "1 waiting" in his menu, reads the proposal and presses "Approve and send". The company's profile has changed. Nobody signed as the company; Bob, who pressed, paid the fee.</p>
<p style="margin:0 0 10px"><b>2. A union the company is a member of.</b> <b>tradeunion</b> acts by vote: 60 votes, 31 carry a motion. larimerllc holds 12, Dave 20, Erin 16. Dave moves to pay the printer 500 psi. Alice, acting as larimerllc, presses "Vote yes" on the union's page; again it becomes a proposal at larimerllc, Bob approves, the company's 12 votes are cast, the motion has passed, Dave presses "Send it now", and the printer has 500 psi more, once. Erin, who did nothing, sees what her union did.</p>
<p style="margin:0 0 10px"><b>3. Two steps away.</b> Alice goes through larimerllc into tradeunion and changes the union's profile. The union asks for a motion's title, larimerllc asks why, and what Alice signs is one proposal at larimerllc to move that motion. Bob approves; Dave votes and sends; the union has the name Alice typed. Last, the union's own page opened three deep is larimerllc's page: its 12 votes, Alice's name nowhere on it.</p>
<p style="margin:0 0 10px"><b>4. A company among the approvers of another.</b> <b>lholdings</b> needs both of its approvers: Carol, and the company larimerllc. Carol proposes its name; larimerllc's approval is itself something larimerllc decides, so it becomes a proposal at larimerllc: its approval and, because that is the last one lholdings needs, the send with it. Bob approves that and sends it; in the same transaction lholdings has its two approvals and acts, and nobody has to come back to press Send. <i>Not in the browser yet:</i> Alice cannot enter lholdings through larimerllc, another account of the same kind, for the same reason as the Wallet (the node still answers a page as the person); her proposal at larimerllc is made from the command line here.</p>
<p style="margin:0 0 16px"><b>5. The people change.</b> Bob and Carol take Alice out of larimerllc, and later put her back. Bob has the account's People page open the whole time and touches nothing: the list follows by itself, because the account's service tells every open page when its people change. Alice is acting as larimerllc with the Profile form open when she is taken out: she presses nothing, and her screen says "You are no longer acting as larimerllc. You are now yourself, alice." and waits for her OK. The union does the same when its votes change: Erin's open union page shows her new votes and the new total by itself.</p>
<p style="margin:0 0 16px"><b>6. Making an account public.</b> A public account is one anyone signed in can look into: everything a member with View sees, in every app. Bob turns the switch on for larimerllc and the page says so at once, and again when he presses Save, before anything is proposed; he cancels. When it is proposed all the same, Alice reads the same words on the proposal she is asked to approve. It is withdrawn: no account of the demo is public.</p>
<div style="border:2px solid #8a5a00;border-radius:10px;padding:10px 16px;margin:0 0 16px;background:#fff8e6">
<b>Not real yet</b>
<ul style="margin:6px 0 0;padding-left:20px">
<li>Opening a payment is done from the command line here (steps marked so): the Wallet does not open for larimerllc or tradeunion yet.</li>
<li>The reason: an app opened for a shared account is told the shared account, but its questions still reach the node as the person. So the app's server side can see who is behind the account, and the Wallet cannot load the account's balance. The fix is a change to the node that is still to be approved.</li>
<li>For the same reason Alice cannot yet enter lholdings through larimerllc (story 4): lholdings answers only its own approvers, larimerllc and Carol, and the node still asks as Alice. That one step is done from the command line. Tried on the pages, Home keeps her as larimerllc, does not go further, and says so${fs.existsSync(`${BOARD}/social-rolesdemo-nested-not-entered.png`) ? ' (<a href="social-rolesdemo-nested-not-entered.png">picture</a>: her screen after the try: still alice › larimerllc, and the words "lholdings could not be entered through larimerllc yet", which stay until she closes them)' : ""}.</li>
<li>A caution about story 3: the trade union works two steps away only because the union's demo service answers its questions to anybody. It is not proof that a private account can be read through another account; that waits for the same change to the node.</li>
<li>While somebody acts as a shared account the Wallet still does not load for it (the reason above). It now waits between tries instead of asking without a pause; the count is in the steps below.</li>
<li>The union's open page follows a change of its members and votes by itself. It does not yet follow a new motion or a vote cast from somewhere else: the union's service says nothing about those, so that page shows them when it is opened or looked at again.</li>
<li>Everything else below is pressed on the real pages and signed in the browser; what larimerllc's people approve is sent by the one of them who presses, in their own signed transaction; tradeunion's own send carries no signature and is pushed by Home.</li>
</ul></div>
<p style="margin:0 0 8px"><b>The cast.</b> alice, bob, carol: the three approvers of <b>larimerllc</b> (2 of 3 must approve). <b>lholdings</b>: larimerllc and carol, both must approve. <b>tradeunion</b>: larimerllc 12 votes, dave 20, erin 16, franksons 6, harborcoop 6; a motion passes at 31 of 60. The printer is paid. Every picture is of the real pages on real data; the mark on each step says how the step was driven.</p>
<p style="margin:0 0 16px">The same accounts on a terminal: <a href="social-rolesdemo-terminal-shared-accounts.txt">Shared accounts in the terminal client, as bob</a> (what waits, and an approval made there), and <a href="social-rolesdemo-terminal-union-vote.txt">Union Vote in the terminal client, as erin</a>.</p>
${told
    .map(
        (s) => `<div style="border:1px solid #d5d9df;border-radius:10px;margin:18px 0;padding:14px 16px">
<div style="display:flex;gap:10px;align-items:baseline;flex-wrap:wrap"><b style="font-size:18px">${s.nn}. ${esc(s.title)}</b>${s.who ? `<span style="color:#555">in ${esc(s.who)}'s browser</span>` : ""}</div>
<p style="margin:6px 0">${mark(s.how)}${s.failed ? ' <span style="background:#b42318;color:#fff;border-radius:4px;padding:2px 8px;font-size:12px;font-weight:700">FAILED</span>' : ""}</p>
${s.said ? `<p style="margin:6px 0;color:#333">The chain, read after the step: ${esc(s.said)}</p>` : ""}${s.failed ? `<p style="margin:6px 0;color:#b42318">${esc(s.failed)}</p>` : ""}
${s.file ? `<img src="${s.file}" alt="${esc(s.title)}" style="width:100%;border:1px solid #d5d9df;border-radius:6px">` : ""}
</div>`,
    )
    .join("\n")}
</body></html>
`;
    fs.writeFileSync(`${BOARD}/social-rolesdemo.html`, html);
};

// ------------------------------------------------------------------ the pages
const text = async (locator) => (await locator.innerText().catch(() => "")).replace(/\s+/g, " ").trim();
/** The frame of `app` in the person's dock, once `ready(frame)` holds. */
const frame = async (p, app, ready, what) => {
    for (const end = Date.now() + T; ; ) {
        const f = frameOf(p.page, app);
        if (f && (await ready(f).catch(() => false))) return f;
        if (Date.now() > end) throw new Error(`${p.name}: ${what} did not show: ${f ? (await text(f.locator("body"))).slice(0, 300) : `no frame of ${app}`}`);
        await p.page.waitForTimeout(300);
    }
};
/** A frame anywhere in the person's page whose address starts so (the body of Home's one window). */
const frameAt = async (p, start, ready, what) => {
    for (const end = Date.now() + T; ; ) {
        const f = p.page.frames().find((x) => x.url().startsWith(start));
        if (f && (await ready(f).catch(() => false))) {
            await settled(p);
            // An ask page waits for the person with a call open: the library's progress strip must not lie over it.
            if (start.endsWith("/ask.html")) {
                await p.page.waitForTimeout(1200);
                check(!(await f.locator("psibase-progress .strip").isVisible().catch(() => false)), `${what} has drawn, and a "Loading…" strip still lies over it: "${await text(f.locator("psibase-progress .strip"))}"`);
            }
            return f;
        }
        if (Date.now() > end) throw new Error(`${p.name}: ${what} did not show: ${(await text(p.page.locator("body"))).slice(0, 300)}`);
        await p.page.waitForTimeout(300);
    }
};
/** Home's "Loading…" strip is gone (it lies over the top of the window's body while the dock is still asking). */
const settled = async (p) => {
    const strip = p.page.locator("text=/Loading…/ >> visible=true");
    for (const end = Date.now() + 20000; (await strip.count().catch(() => 0)) > 0; await p.page.waitForTimeout(250)) if (Date.now() > end) return console.log(`          (${p.name}: Home's "Loading…" strip stayed up for 20 s)`);
    await p.page.waitForTimeout(300);
};
/** Whether the ask page's Continue button can be pressed as the window stands: inside its frame's own view, and the frame not covered there. */
const inReach = async (p, f, selector) => {
    const inside = await f.locator(selector).evaluate((b) => { const r = b.getBoundingClientRect(); return r.top >= 0 && r.bottom <= window.innerHeight && r.height >= 30; });
    const box = await f.locator(selector).boundingBox();
    const at = await p.page.evaluate(([x, y]) => { let e = document.elementFromPoint(x, y); while (e?.shadowRoot?.elementFromPoint(x, y) && e.shadowRoot.elementFromPoint(x, y) !== e) e = e.shadowRoot.elementFromPoint(x, y); return e?.tagName ?? ""; }, [box.x + box.width / 2, box.y + box.height / 2]);
    return { ok: inside && at === "IFRAME", inside, at };
};
/** Home, as the person themself: a role entered earlier is kept across a reload, and is left here. */
const homeAsSelf = async (p) => {
    await p.page.goto(`${HOME}/`);
    await p.page.waitForFunction((who) => window.__home?.account === who, p.name, { timeout: T });
    await p.page.waitForTimeout(600);
    if (await p.page.evaluate(() => !!window.__home?.role)) {
        await p.page.click("#me");
        await p.page.click("[data-role-return]");
        await p.page.waitForFunction(() => !window.__home?.role, null, { timeout: T });
    }
};
const waitingPage = async (p, id) => {
    await homeAsSelf(p);
    await p.page.goto(`${HOME}/@auth-multi/#/larimerllc/waiting${id ? `/${id}` : ""}`);
    return frame(p, "auth-multi", async (f) => (await f.locator('#tab[data-tab="waiting"]').count()) > 0 && (id ? (await f.locator('[data-do="approve"], [data-do="send"], [data-do="withdraw"]').count()) > 0 : (await f.locator("[data-proposal], [data-card]").count()) > 0), `larimerllc's Waiting${id ? ` (proposal ${id})` : ""}`);
};
const menu = async (p) => {
    await homeAsSelf(p);
    await p.page.waitForSelector("#me", { timeout: T });
    await p.page.click("#me");
    await p.page.waitForSelector('[data-role-enter="larimerllc"]', { timeout: T });
    return text(p.page.locator('[data-role-enter="larimerllc"]'));
};
/** Types a name into the Profile page and presses Save (the page fills its form in when the account's profile arrives, which may be after the typing: typed again until it stays). */
const saveProfile = async (p, f, name, bio) => {
    for (const end = Date.now() + T; ; ) {
        await f.fill("#display-name", name);
        await f.fill("#bio", bio);
        await p.page.waitForTimeout(1500);
        if ((await f.locator("#display-name").inputValue()) === name && (await f.locator("#save:not([disabled])").count())) break;
        if (Date.now() > end) throw new Error(`${p.name}: the Profile page would not take the name`);
    }
    await f.click("#save");
};
/** Enters a role from the account menu (the first, or the next rung while in one). */
const enter = async (p, role) => {
    const row = p.page.locator(`[data-role-enter="${role}"]`);
    if (!(await row.isVisible().catch(() => false))) await p.page.click("#me");
    await row.waitFor({ state: "visible", timeout: T });
    await row.click();
    await p.page.waitForFunction((role) => window.__home?.role?.account === role, role, { timeout: T });
    await p.page.waitForTimeout(800);
};
/** bob presses the one button of a proposal that lacks one approval: his approval and the send, one transaction of his own. */
const approveAndSend = async (p, id) => {
    const f = await waitingPage(p, id);
    const button = f.locator('[data-do="approve"]');
    const label = await text(button);
    check(label === "Approve and send", `the button says "${label}"`);
    await button.click();
    return f;
};

// ------------------------------------------------------------------ the walk
const NAME = `Larimer LLC ${rand().slice(0, 3)}`;
let alice, bob, dave, erin;
let nestedNote = "";
const people = []; // more of the cast, as they come
let ended = "";
try {
    alice = await castMember("alice");
    await step(alice, "alice-roles", "alice signs in with her key file; her account menu lists the shared account she may act as", "page", async () => {
        // The Account page is no app of the list (no store listing, not pre-added) and opens all the same.
        await alice.page.goto(`${HOME}/@auth-sig/#/security`);
        await frame(alice, "auth-sig", async (f) => (await f.locator("#page h1, #page h2").count()) > 0, "the Account page (Sign-in & security)");
        await homeAsSelf(alice);
        if (process.env.NO_ACCOUNT_TILE === "1") check((await alice.page.locator('a.app-row[data-open="auth-sig"]').count()) === 0, "Home's app list has a tile for the Account page");
        const row = await menu(alice);
        check(/larimerllc/.test(row) && /Approve/.test(row), `the menu's row says: ${row}`);
        const rows = asPerson("alice", "roles", "roles_of", { who: "alice" });
        check(rows.some((r) => r.account === "larimerllc" && r.level === "approve"), `the registry says ${JSON.stringify(rows)}`);
        return `the registry gives alice ${rows.map((r) => `${r.account} (${r.level}${r.via ? `, through ${r.via}` : ""})`).join(", ")}; the menu's row: "${row}"`;
    });

    await step(alice, "alice-enters", "alice enters larimerllc: Home's bar says whom she acts as", "page", async () => {
        await enter(alice, "larimerllc");
        const role = await alice.page.evaluate(() => window.__home.role);
        check(role.level === "approve" && role.path.join(">") === "alice>larimerllc", `Home's role: ${JSON.stringify(role)}`);
        // A RELOAD IN A ROLE keeps the role (what is pressed next must not be alice's own act).
        await alice.page.reload();
        await alice.page.waitForFunction(() => window.__home?.account === "alice" && window.__home?.role?.account === "larimerllc", null, { timeout: T });
        return `Home acts for ${role.path.join(" › ")} (${role.level}), and still does after the page is loaded afresh`;
    });

    const before = open().map((p) => p.id);
    const ownProfile = () => JSON.stringify(asks("profiles", '{ profile(account: "alice") { displayName bio } }').profile);
    const aliceProfile = ownProfile();
    let ask;
    await step(alice, "alice-asked-why", "alice saves larimerllc's Profile; larimerllc's own service asks why, on its own page, showing the whole of what would be sent", "page", async () => {
        // (Opened from Home's own list: the role is held by the page; a reload is alice herself again.)
        await alice.page.click('a.app-row[data-open="profiles"]');
        const f = await frame(alice, "profiles", async (f) => (await f.locator("#display-name").count()) > 0, "the Profile page");
        check((await alice.page.evaluate(() => window.__home?.role?.account)) === "larimerllc", "Home is no longer acting as larimerllc");
        await saveProfile(alice, f, NAME, "Three partners, two signatures.");
        ask = await frameAt(alice, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
        const head = await text(ask.locator("h1"));
        const rule = await text(ask.locator("[data-rule]"));
        const whole = await ask.locator("[data-whole] li").evaluateAll((items) => items.map((li) => `${li.dataset.action}: ${li.querySelector("b").textContent}`));
        check(head === "larimerllc sends by proposal", `the ask page's head: ${head}`);
        check(/^2 of its 3 approvers must approve/.test(rule), `its rule: ${rule}`);
        check(whole.length >= 1 && whole.every((w) => w.startsWith("profiles/")), `the whole of it: ${JSON.stringify(whole)}`);
        // (An account that never saved a profile also has no provider yet: the one Save is both actions, asked about once.)
        if (process.env.NO_PROVIDER === "1") check(whole.length === 2, `a first Save lists ${whole.length} actions, not both: ${JSON.stringify(whole)}`);
        const reach = await inReach(alice, ask, '[data-do="continue"]');
        check(reach.ok, `the page's Continue button is not in reach without scrolling: ${JSON.stringify(reach)}`);
        check((await ask.locator("#reason").getAttribute("placeholder")) === "Say why, for the other approvers", "the Why box suggests a reason of its own");
        check(open().every((p) => before.includes(p.id)), "a proposal was made before alice answered");
        check(ownProfile() === aliceProfile, `the save went out as alice herself: her own profile is now ${ownProfile()}`);
        return `nothing sent yet (the chain has no new proposal, and alice's own profile is untouched). The page shows: "${rule}" and ${whole.map((w) => `"${w}"`).join(", ")}`;
    });

    let first, others;
    await step(alice, "alice-proposed", "alice says why and goes on: the proposal is her own signed transaction; her Waiting tab has it", "page", async () => {
        // (One Save of the Profile page may be more than one transaction: its name, and where it is reached. Each
        // is asked about on its own; alice gives the same reason.)
        let asked = 0;
        for (let quiet = Date.now() + 12000; Date.now() < quiet; await alice.page.waitForTimeout(400)) {
            const f = alice.page.frames().find((x) => x.url().startsWith(`https://auth-multi.${root}/ask.html`));
            if (!f || !(await f.locator('[data-do="continue"]:not([disabled])').count().catch(() => 0)) || (await f.locator("#reason").inputValue().catch(() => "x")) !== "") continue;
            await f.fill("#reason", "Our registered name, for everybody who pays us");
            await f.click('[data-do="continue"]');
            asked++;
            quiet = Date.now() + 12000;
        }
        const made = await until("alice's proposal", open, (all) => all.filter((p) => !before.includes(p.id)).length >= asked, 45000);
        const fresh = made.filter((p) => !before.includes(p.id));
        first = fresh.find((p) => p.actions.some((a) => a.method.toLowerCase() === "setprofile"));
        check(first, `no proposal sets the profile: ${JSON.stringify(fresh.map((p) => p.actions.map((a) => a.method)))}`);
        others = fresh.filter((p) => p.id !== first.id);
        check(asked === 1 && others.length === 0, `one Save was asked about ${asked} times and made ${fresh.length} proposals`);
        if (process.env.NO_PROVIDER === "1") check(first.actions.length === 2, `the first Save's proposal holds ${first.actions.length} actions, not both`);
        check(first.proposer === "alice" && first.reason === "Our registered name, for everybody who pays us", `the proposal: ${JSON.stringify(first).slice(0, 300)}`);
        check(first.approvals === 1 && first.approvals_needed === 2 && !first.complete, `its approvals: ${first.approvals} of ${first.approvals_needed}`);
        check(first.actions.every((a) => a.sender === "larimerllc" && a.service === "profiles"), `its actions: ${JSON.stringify(first.actions.map((a) => `${a.sender}>${a.service}::${a.method}`))}`);
        const note = await profileSaidProposed(alice);
        check(/Proposed for larimerllc /.test(note), `the Profile page's note: ${note}`);
        const f = await waitingPage(alice);
        await f.locator(`[data-proposal="${first.id}"]`).waitFor({ timeout: T });
        check(ownProfile() === aliceProfile, `alice's own profile changed: ${ownProfile()}`);
        return `proposal ${first.id} by alice: ${first.actions.map((a) => `larimerllc → ${a.service}::${a.method}`).join(", ")}; 1 of 2 approvals (alice's came with it); bob or carol can approve${others.length ? `. The one Save was ${asked} transactions, each asked about on its own: also proposal ${others.map((p) => `${p.id} (${p.actions.map((a) => a.method).join(", ")})`).join(", ")}` : ""}`;
    });

    await step(alice, "alice-in-role-own-page", "alice, acting as larimerllc, loads larimerllc's own page afresh: the account's service still knows her as alice, and Waiting loads", "page", async () => {
        await menu(alice);
        await enter(alice, "larimerllc");
        await alice.page.goto(`${HOME}/@auth-multi/#/larimerllc/waiting`);
        await alice.page.waitForFunction(() => window.__home?.role?.account === "larimerllc", null, { timeout: T });
        const f = await frame(alice, "auth-multi", async (f) => (await f.locator(`[data-proposal="${first.id}"]`).count()) > 0, `larimerllc's Waiting with proposal ${first.id}, in the role`);
        const toldAs = await f.evaluate(async () => (await import("/common/common-lib.js")).account.ready);
        // (Whatever name the frame is told, the page asks the service whom it answers: the proposal is "by you".)
        const card = await text(f.locator(`[data-proposal="${first.id}"]`));
        check(/proposed by you/.test(card), `the page does not know alice proposed it: ${card.slice(0, 200)}`);
        if (process.env.TOLD_PERSON === "1") check(toldAs === "alice", `auth-multi's page is told "${toldAs}", not the person`);
        return `in the role alice › larimerllc, after a fresh load, larimerllc's page lists proposal ${first.id} as "proposed by you" (the frame is told "${toldAs}"; the page asks the service whom it answers)`;
    });

    bob = await castMember("bob");
    await step(bob, "bob-menu", "bob signs in: his menu says something waits at larimerllc", "page", async () => {
        const row = await menu(bob);
        const rows = asPerson("bob", "roles", "roles_of", { who: "bob" });
        const waiting = rows.find((r) => r.account === "larimerllc")?.waiting;
        check(waiting >= 1, `the registry says ${waiting} wait for bob`);
        check(new RegExp(`${waiting} waiting`).test(row), `the menu's row says: ${row}`);
        return `the registry: ${waiting} waiting for bob at larimerllc; the menu's row: "${row}"`;
    });

    await step(bob, "bob-reads", "bob opens it under Waiting: what would be sent, as the Profile app itself describes it, who proposed it and why", "page", async () => {
        const f = await waitingPage(bob, first.id);
        const page = await text(f.locator("#page"));
        check(page.includes("Our registered name, for everybody who pays us") && page.includes("alice"), `the page: ${page.slice(0, 300)}`);
        check(page.includes("Live data from this network"), "the page does not say its data is live");
        return `the page's own words: "${(await text(f.locator(".says"))).slice(0, 200)}"`;
    });

    await step(bob, "bob-approved-sent", 'bob presses "Approve and send": his approval and the send are one transaction of his own, which he pays for; its actions run as larimerllc', "page", async () => {
        await approveAndSend(bob, first.id);
        const closed = await until(`proposal ${first.id} in larimerllc's history`, history, (all) => all.some((h) => h.id === first.id), 60000);
        const mine = closed.find((h) => h.id === first.id);
        check(mine.outcome === "executed", `it ended as ${mine.outcome}`);
        check(mine.approved.map((a) => a.member).join(",") === "alice,bob", `approved by ${JSON.stringify(mine.approved)}`);
        for (const p of others) {
            await approveAndSend(bob, p.id);
            await until(`proposal ${p.id} in larimerllc's history`, history, (all) => all.some((h) => h.id === p.id && h.outcome === "executed"), 60000);
        }
        await waitingPage(bob);
        await bob.page.waitForTimeout(1500);
        return `proposal ${first.id}: ${mine.outcome}, approved by ${mine.approved.map((a) => a.member).join(" and ")}${others.length ? `; likewise ${others.map((p) => p.id).join(", ")}` : ""}`;
    });

    await step(alice, "llc-has-its-name", "larimerllc's Profile on the chain is what alice wrote: the shared account acted. alice's Waiting tab files the proposal under Done", "page", async () => {
        const profile = asks("profiles", '{ profile(account: "larimerllc") { displayName bio } }').profile;
        check(profile?.displayName === NAME, `larimerllc's profile on the chain: ${JSON.stringify(profile)}`);
        const f = await waitingPage(alice);
        await f.locator(`[data-closed="${first.id}"][data-outcome="executed"]`).waitFor({ timeout: T });
        return `profiles says larimerllc's display name is "${profile.displayName}" ("${profile.bio}")`;
    });

    // ---------------------------------------------------------------- part 2
    const known = motions().map((m) => m.id);
    const printerBefore = psiOf("printer");
    let motion, second;
    await step(null, "", "dave moves, at tradeunion, to pay the printer 500 psi, with his 20 votes for", "command line", async () => {
        push("dave", { sender: "dave", service: "union-vote", method: "propose", data: { account: "tradeunion", title: "Pay the printer", voteYes: true, actions: [{ sender: "tradeunion", service: "tokens", method: "transfer", rawData: pack("transfer", "tradeunion", "printer", "5000000", "Pay the printer") }] } });
        motion = (await until("the motion", motions, (all) => all.some((m) => !known.includes(m.id)))).find((m) => !known.includes(m.id));
        check(motion.yes === 20 && !motion.passed, `the motion: ${JSON.stringify(motion)}`);
        return `motion ${motion.id} "Pay the printer": tradeunion → tokens::transfer 500 psi to printer; 20 of 60 yes. Signed by dave with his key file: a payment can only be moved from the Wallet opened as tradeunion, and the Wallet does not open for a role account yet.`;
    });

    await step(alice, "alice-votes-as-llc", "alice, acting as larimerllc, opens the motion on the union's page and presses \"Vote yes\": larimerllc's own service asks why", "page", async () => {
        await menu(alice);
        await enter(alice, "larimerllc");
        await alice.page.goto(`${HOME}/@union-vote/?motion=${motion.id}`);
        await alice.page.waitForFunction(() => window.__home?.role?.account === "larimerllc", null, { timeout: T });
        const f = await frame(alice, "union-vote", async (f) => (await f.locator('[data-act="vote-yes"]').count()) > 0, `motion ${motion.id} with larimerllc's vote buttons`);
        const had = open().map((p) => p.id);
        await f.click('[data-act="vote-yes"]');
        ask = await frameAt(alice, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
        const whole = await ask.locator("[data-whole] li").evaluateAll((items) => items.map((li) => `${li.dataset.action}: ${li.querySelector("b").textContent}`));
        check(whole.length === 1 && whole[0].startsWith("union-vote/vote"), `the whole of it: ${JSON.stringify(whole)}`);
        check(motions().find((m) => m.id === motion.id).yes === 20, "larimerllc's vote was cast before its approvers agreed");
        second = had;
        return `nothing sent yet (the motion still has 20 yes). larimerllc's page shows, in the union's words: "${whole[0]}"`;
    });

    await step(alice, "alice-proposed-vote", "alice says why: her signed transaction is the proposal at larimerllc to vote yes", "page", async () => {
        const had = second;
        await ask.fill("#reason", "The printer's invoice for the spring leaflets");
        await ask.click('[data-do="continue"]');
        second = (await until("the proposal", open, (all) => all.some((p) => !had.includes(p.id)), 45000)).find((p) => !had.includes(p.id));
        check(second.proposer === "alice" && second.actions.length === 1 && second.actions[0].service === "union-vote" && second.actions[0].method === "vote", `the proposal: ${JSON.stringify(second).slice(0, 300)}`);
        check(motions().find((m) => m.id === motion.id).yes === 20, "larimerllc's vote was cast before its approvers agreed");
        const notice = await saidProposed(alice, "larimerllc");
        return `proposal ${second.id} by alice: larimerllc → union-vote::vote(${motion.id}, yes); 1 of 2 approvals; the motion still has 20 yes. The union's page says "${notice}", not that the vote was cast`;
    });


    await step(bob, "bob-reads-vote", "bob reads it: the union's own service describes what larimerllc would do there", "page", async () => {
        const f = await waitingPage(bob, second.id);
        const says = await text(f.locator(".says"));
        check(/Pay the printer/.test(says) && /union-vote/.test(says), `the description: ${says}`);
        return `"${says.slice(0, 200)}"`;
    });

    await step(bob, "bob-sent-vote-passed", 'bob presses "Approve and send": larimerllc\'s 12 votes are cast; 32 of 60, the motion has passed', "page", async () => {
        await approveAndSend(bob, second.id);
        const m = await until("larimerllc's vote", () => motions().find((x) => x.id === motion.id), (x) => x.yes === 32, 60000);
        check(m.passed && m.state === "open", `the motion: ${JSON.stringify(m)}`);
        check(psiOf("printer") === printerBefore, "the printer was paid before the motion was carried out");
        await bob.page.waitForTimeout(2500);
        return `motion ${m.id}: ${m.yes} of ${m.total} yes, passed, not carried out yet; the printer still has ${printerBefore.toFixed(4)} psi`;
    });

    dave = await castMember("dave");
    const motionPage = async (p, id = motion.id) => {
        await homeAsSelf(p);
        await p.page.goto(`${HOME}/@union-vote/?motion=${id}`);
        return frame(p, "union-vote", async (f) => (await f.locator(`.uv-body[data-motion="${id}"]`).count()) > 0, `motion ${id} on the union's page`);
    };
    await step(dave, "dave-reads-motion", "dave opens the motion he moved: it has passed and waits to be sent", "page", async () => {
        const f = await motionPage(dave);
        const body = await text(f.locator(".uv-body"));
        check(/Pay the printer/.test(body) && (await f.locator('[data-act="execute"]').count()) === 1, `the motion's page: ${body.slice(0, 300)}`);
        return `the page: "${body.slice(0, 220)}"`;
    });

    await step(dave, "dave-carried-out", 'dave presses "Send it now": the union\'s own send, with no signature, paid by the union; the printer has 500 psi more', "page", async () => {
        const f = frameOf(dave.page, "union-vote");
        await f.click('[data-act="execute"]');
        const m = await until("the motion carried out", () => motions().find((x) => x.id === motion.id), (x) => x.state === "executed", 60000);
        const after = psiOf("printer");
        check(Math.abs(after - printerBefore - 500) < 0.00005, `the printer had ${printerBefore}, has ${after}`);
        await motionPage(dave);
        await dave.page.waitForTimeout(1500);
        return `motion ${m.id}: ${m.state}; the printer had ${printerBefore.toFixed(4)} psi, has ${after.toFixed(4)}`;
    });

    erin = await castMember("erin");
    await step(erin, "erin-sees", "erin, who did not vote, sees what her union did", "page", async () => {
        await erin.page.goto(`${HOME}/@union-vote/?union=tradeunion`);
        const f = await frame(erin, "union-vote", async (f) => (await f.locator(`[data-motion="${motion.id}"]`).count()) > 0, "the union's page");
        const row = await text(f.locator(`[data-motion="${motion.id}"]`).first());
        check(/Carried out/.test(row), `the motion's row: ${row}`);
        return `the union's page: "${row}"`;
    });

    // ---------------------------------------------------------------- part 3: two rungs, all of it in the browsers
    const UNION = `Trade Union ${rand().slice(0, 3)}`;
    const hadMotions = motions().map((m) => m.id);
    const hadProposals = open().map((p) => p.id);
    await step(alice, "alice-two-rungs", "alice enters larimerllc, and through it tradeunion: Home's bar shows both rungs", "page", async () => {
        await menu(alice);
        await enter(alice, "larimerllc");
        await enter(alice, "tradeunion");
        const role = await alice.page.evaluate(() => window.__home.role);
        check(role.path.join(">") === "alice>larimerllc>tradeunion", `Home's role: ${JSON.stringify(role)}`);
        return `Home acts for ${role.path.join(" › ")} (${role.level}); the bar: "${await text(alice.page.locator("#me"))}"`;
    });

    await step(alice, "union-asks-title", "alice saves tradeunion's Profile: the union's own service asks, on its page, for the motion's title and whether larimerllc votes yes with it", "page", async () => {
        await alice.page.click('a.app-row[data-open="profiles"]');
        const f = await frame(alice, "profiles", async (f) => (await f.locator("#display-name").count()) > 0, "the Profile page");
        await saveProfile(alice, f, UNION, "Sixty votes; thirty-one carry a motion.");
        ask = await frameAt(alice, `https://union-vote.${root}/ask.html`, async (f) => (await f.locator("#title").count()) > 0, "union-vote's ask page");
        const says = await text(ask.locator("[data-says]"));
        check(/profiles/.test(says), `what the page says would be sent: ${says}`);
        check(await ask.locator("#vote-yes").isChecked(), "the yes vote is not offered ticked");
        check(open().every((p) => hadProposals.includes(p.id)) && motions().every((m) => hadMotions.includes(m.id)), "something was sent before alice answered");
        return `nothing sent yet. The union's page shows what the motion would do: "${says.slice(0, 160)}"`;
    });

    await step(alice, "llc-asks-why", "alice names the motion and goes on: now larimerllc's service asks why, showing what larimerllc would send: the motion at the union", "page", async () => {
        await ask.fill("#title", "Give the union its name");
        await ask.click('[data-act="continue"]');
        ask = await frameAt(alice, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
        const whole = await ask.locator("[data-whole] li").evaluateAll((items) => items.map((li) => `${li.dataset.action}: ${li.querySelector("b").textContent}`));
        check(whole.length === 1 && whole[0].startsWith("union-vote/propose"), `the whole of it: ${JSON.stringify(whole)}`);
        check(open().every((p) => hadProposals.includes(p.id)), "a proposal was made before alice answered");
        return `nothing sent yet. larimerllc's page shows what larimerllc would send: "${whole[0]}"${/Move a motion at tradeunion/.test(whole[0]) ? " (the union's own words, through the dock)" : " (the plain line: the dock did not hand this page the union's own description of it)"}`;
    });

    let thirds;
    await step(alice, "alice-proposed-nested", "alice says why: what she signs is a proposal at larimerllc to open the motion at tradeunion; nothing is signed as larimerllc or tradeunion", "page", async () => {
        // (As with larimerllc's own Profile: the one Save may be more than one transaction; each unwinds by itself,
        // through the union's page and then larimerllc's.)
        let asked = 0;
        for (let quiet = Date.now() + 12000; Date.now() < quiet; await alice.page.waitForTimeout(400)) {
            const u = alice.page.frames().find((x) => x.url().startsWith(`https://union-vote.${root}/ask.html`));
            if (u && (await u.locator('[data-act="continue"]:not([disabled])').count().catch(() => 0)) && (await u.locator("#title").inputValue().catch(() => "Give the union its name")) !== "Give the union its name") {
                await u.fill("#title", "Give the union its name");
                await u.click('[data-act="continue"]');
                quiet = Date.now() + 12000;
                continue;
            }
            const f = alice.page.frames().find((x) => x.url().startsWith(`https://auth-multi.${root}/ask.html`));
            if (!f || !(await f.locator('[data-do="continue"]:not([disabled])').count().catch(() => 0)) || (await f.locator("#reason").inputValue().catch(() => "x")) !== "") continue;
            await f.fill("#reason", "The union should be findable by its name");
            await f.click('[data-do="continue"]');
            asked++;
            quiet = Date.now() + 12000;
        }
        check(asked === 1, `larimerllc's page asked why ${asked} times for the one Save`);
        thirds = (await until("alice's proposal", open, (all) => all.filter((p) => !hadProposals.includes(p.id)).length >= asked, 45000)).filter((p) => !hadProposals.includes(p.id));
        for (const third of thirds) check(third.proposer === "alice" && third.actions.length === 1 && third.actions[0].sender === "larimerllc" && third.actions[0].service === "union-vote" && third.actions[0].method === "propose", `the proposal: ${JSON.stringify(third).slice(0, 400)}`);
        check(thirds.length === 1, `the one Save made ${thirds.length} proposals`);
        nestedNote = await profileSaidProposed(alice);
        check(motions().every((m) => hadMotions.includes(m.id)), "a motion opened before larimerllc's approvers agreed");
        await alice.page.waitForTimeout(1500);
        return `proposal ${thirds.map((p) => p.id).join(", ")} by alice: larimerllc → union-vote::propose; 1 of 2 approvals; no motion at the union yet. The Profile page says "${nestedNote}"${thirds.length > 1 ? ` (the one Save was ${thirds.length} transactions, each unwound by itself)` : ""}`;
    });

    let named;
    await step(bob, "bob-sent-nested", 'bob presses "Approve and send": larimerllc opens the motion "Give the union its name" at the union', "page", async () => {
        for (const third of thirds) {
            await approveAndSend(bob, third.id);
            await until(`proposal ${third.id} in larimerllc's history`, history, (all) => all.some((h) => h.id === third.id && h.outcome === "executed"), 60000);
        }
        named = (await until("the motions at tradeunion", motions, (all) => all.filter((m) => !hadMotions.includes(m.id)).length >= thirds.length, 60000)).filter((m) => !hadMotions.includes(m.id));
        for (const m of named) check(m.proposer === "larimerllc" && m.title === "Give the union its name" && m.yes === 12 && !m.passed, `the motion: ${JSON.stringify(m)}`);
        await bob.page.waitForTimeout(2500);
        return `motion ${named.map((m) => m.id).join(", ")} "Give the union its name", moved by larimerllc: 12 of 60 yes`;
    });

    await step(dave, "dave-carried-nested", 'dave votes yes and presses "Send it now": tradeunion has the name alice typed two rungs up', "page", async () => {
        for (const one of named) {
            const f = await motionPage(dave, one.id);
            await f.click('[data-act="vote-yes"]');
            await until("dave's vote", () => motions().find((x) => x.id === one.id), (x) => x.passed, 60000);
            const g = await motionPage(dave, one.id);
            await g.click('[data-act="execute"]');
            await until("the motion carried out", () => motions().find((x) => x.id === one.id), (x) => x.state === "executed", 60000);
        }
        const profile = asks("profiles", '{ profile(account: "tradeunion") { displayName bio } }').profile;
        check(profile?.displayName === UNION, `tradeunion's profile on the chain: ${JSON.stringify(profile)}`);
        await motionPage(dave, named[named.length - 1].id);
        await dave.page.waitForTimeout(1500);
        return `motion ${named.map((m) => m.id).join(", ")}: carried out (32 of 60 yes); profiles says tradeunion's display name is "${profile.displayName}"`;
    });
    // ---------------------------------------------------------------- part 4: the union's own page, three deep
    const fourthKnown = motions().map((m) => m.id);
    let banner;
    await step(null, "", "dave moves, at tradeunion, to buy a banner for 100 psi, with his 20 votes for", "command line", async () => {
        push("dave", { sender: "dave", service: "union-vote", method: "propose", data: { account: "tradeunion", title: "Buy a banner", voteYes: true, actions: [{ sender: "tradeunion", service: "tokens", method: "transfer", rawData: pack("transfer", "tradeunion", "printer", "1000000", "A banner") }] } });
        banner = (await until("the motion", motions, (all) => all.some((m) => !fourthKnown.includes(m.id)))).find((m) => !fourthKnown.includes(m.id));
        check(banner.yes === 20 && !banner.passed, `the motion: ${JSON.stringify(banner)}`);
        return `motion ${banner.id} "Buy a banner": 20 of 60 yes. By command line, for the same reason as before.`;
    });

    let hadFourth;
    await step(alice, "union-page-three-deep", "alice › larimerllc › tradeunion opens the union's own page: the page is larimerllc's (its 12 votes), alice's name nowhere on it; \"Vote yes\" brings larimerllc's ask page, and only that", "page", async () => {
        await menu(alice);
        await enter(alice, "larimerllc");
        await enter(alice, "tradeunion");
        await alice.page.goto(`${HOME}/@union-vote/?motion=${banner.id}`);
        await alice.page.waitForFunction(() => window.__home?.role?.path?.join(">") === "alice>larimerllc>tradeunion", null, { timeout: T });
        const f = await frame(alice, "union-vote", async (f) => (await f.locator(`.uv-body[data-motion="${banner.id}"]`).count()) > 0 && (await f.locator(".uv-row").count()) > 0, `motion ${banner.id} on the union's page`);
        const toldAs = await f.evaluate(async () => (await import("/common/common-lib.js")).account.ready);
        check(toldAs === "larimerllc", `the union's page, three deep, is told "${toldAs}", not the rung below the union (larimerllc)`);
        await f.locator('[data-act="vote-yes"]').waitFor({ timeout: T });
        const mine = await f.locator(".uv-row.mine").evaluateAll((rows) => rows.map((r) => r.dataset.member));
        const body = await text(f.locator("body"));
        check(mine.join(",") === "larimerllc", `the row marked "you" is ${JSON.stringify(mine)}`);
        check(/Your vote counts for 12 votes/.test(body), `the page does not give larimerllc's 12 votes: ${body.slice(0, 300)}`);
        check(!/alice/i.test(body), `alice's name is on the union's page: ${body.slice(0, 400)}`);
        hadFourth = open().map((p) => p.id);
        await f.click('[data-act="vote-yes"]');
        ask = await frameAt(alice, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
        const whole = await ask.locator("[data-whole] li").evaluateAll((items) => items.map((li) => `${li.dataset.action}: ${li.querySelector("b").textContent}`));
        check(whole.length === 1 && whole[0].startsWith("union-vote/vote"), `the whole of it: ${JSON.stringify(whole)}`);
        check(!alice.page.frames().some((x) => x.url().startsWith(`https://union-vote.${root}/ask.html`)), "the union's ask page came up as well: the vote is larimerllc's own, not the union's send");
        check(motions().find((m) => m.id === banner.id).yes === 20 && open().every((p) => hadFourth.includes(p.id)), "something was sent before alice answered");
        return `the union's page is told "${toldAs}"; its "you" row is larimerllc; it says "Your vote counts for 12 votes"; the word alice is not on it. After "Vote yes": larimerllc's ask page alone, showing "${whole[0]}"; nothing sent yet`;
    });

    await step(alice, "three-deep-one-proposal", "alice says why: one proposal at larimerllc, signed by alice, to cast larimerllc's vote; nothing else is sent", "page", async () => {
        await ask.fill("#reason", "A banner for the spring march");
        await ask.click('[data-do="continue"]');
        const made = await until("the proposal", open, (all) => all.some((p) => !hadFourth.includes(p.id)), 45000);
        // (Nothing more may follow: no second ask, no second proposal, no vote, no motion.)
        let more = 0;
        for (const end = Date.now() + 10000; Date.now() < end; await alice.page.waitForTimeout(400)) {
            for (const x of alice.page.frames()) if (/\/ask\.html/.test(x.url()) && (await x.locator('[data-do="continue"]:not([disabled]), [data-act="continue"]:not([disabled])').count().catch(() => 0))) more++;
        }
        check(more === 0, "another ask page came up after alice answered");
        const fresh = open().filter((p) => !hadFourth.includes(p.id));
        check(made && fresh.length === 1, `${fresh.length} proposals were made: ${JSON.stringify(fresh.map((p) => p.id))}`);
        const one = fresh[0];
        check(one.proposer === "alice" && one.actions.length === 1 && one.actions[0].sender === "larimerllc" && one.actions[0].service === "union-vote" && one.actions[0].method === "vote", `the proposal: ${JSON.stringify(one).slice(0, 400)}`);
        check(one.approvals === 1 && !one.complete, `its approvals: ${one.approvals}`);
        const m = motions().find((x) => x.id === banner.id);
        check(m.yes === 20 && motions().length === fourthKnown.length + 1, `the union's motions changed: ${JSON.stringify(m)}`);
        const notice = await saidProposed(alice, "larimerllc");
        return `proposal ${one.id} by alice: larimerllc → union-vote::vote(${banner.id}, yes); 1 of 2 approvals. The union's page says "${notice}". One proposal, no other ask; the motion still has 20 yes (it is left open here: bob or carol can approve)`;
    });
    // ---------------------------------------------------------------- part 5: the same service on both rungs
    // lholdings is a shared account (2 of larimerllc and carol). larimerllc's approval there is itself something
    // larimerllc sends: by proposal, approved by its own people.
    const HOLD = "lholdings";
    const HNAME = `Larimer Holdings ${rand().slice(0, 3)}`;
    const openAt = (account, who) => asPerson(who, "auth-multi", "proposals_of", { account });
    const holdPage = async (p, id) => frame(p, "auth-multi", async (f) => (await f.locator('#tab[data-tab="waiting"]').count()) > 0 && (await f.locator('[data-do="approve"], [data-do="send"], [data-do="withdraw"]').count()) > 0, `${HOLD}'s Waiting (proposal ${id})`);
    let carol, held, llcHad, inner, label;
    /** larimerllc's proposal is the approval of lholdings' proposal and, with it, the send: both larimerllc's own actions, in that order. */
    const isThePair = (p) => p.actions.length === 2 && p.actions.every((x) => x.sender === "larimerllc" && x.service === "auth-multi") && p.actions[0].method === "approve" && p.actions[1].method === "sendPreApproved";
    carol = await castMember("carol");
    people.push(carol);
    await step(carol, "carol-proposes-holdings", "carol, one of the two approvers of lholdings (the other is larimerllc), enters it and saves its Profile: lholdings asks why, and her proposal waits for larimerllc", "page", async () => {
        const row = await menu(carol);
        const rows = asPerson("carol", "roles", "roles_of", { who: "carol" });
        check(rows.some((r) => r.account === HOLD && r.level === "approve"), `the registry says ${JSON.stringify(rows)}`);
        const had = openAt(HOLD, "carol").map((p) => p.id);
        await enter(carol, HOLD);
        await carol.page.click('a.app-row[data-open="profiles"]');
        const f = await frame(carol, "profiles", async (f) => (await f.locator("#display-name").count()) > 0, "the Profile page");
        await saveProfile(carol, f, HNAME, "Holds what the company owns.");
        const a = await frameAt(carol, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
        const head = await text(a.locator("h1"));
        const rule = await text(a.locator("[data-rule]"));
        check(head === `${HOLD} sends by proposal`, `the ask page's head: ${head}`);
        await a.fill("#reason", "The name on the deeds");
        await a.click('[data-do="continue"]');
        held = (await until("carol's proposal", () => openAt(HOLD, "carol"), (all) => all.some((p) => !had.includes(p.id)), 45000)).find((p) => !had.includes(p.id));
        check(held.proposer === "carol" && held.approvals === 1 && held.approvals_needed === 2 && !held.complete, `the proposal: ${JSON.stringify(held).slice(0, 300)}`);
        check(held.actions.every((x) => x.sender === HOLD && x.service === "profiles"), `its actions: ${JSON.stringify(held.actions.map((x) => `${x.sender}>${x.service}::${x.method}`))}`);
        const note = await profileSaidProposed(carol);
        check(new RegExp(`Proposed for ${HOLD} `).test(note), `the Profile page's note: ${note}`);
        return `The Profile page says "${note}". carol's menu row for larimerllc: "${row}". The ask page: "${head}", "${rule}". Proposal ${held.id} at ${HOLD} by carol: ${held.actions.map((x) => `${HOLD} → ${x.service}::${x.method}`).join(", ")}; 1 of 2 approvals; larimerllc's is the one it lacks`;
    });

    // ENTERING lholdings THROUGH larimerllc (the same service on both rungs) does not work in the browser yet: what
    // a page asks still reaches the node as the person, and lholdings' service answers only its own approvers
    // (larimerllc and carol; it is not to learn that alice stands behind larimerllc). SAME_SERVICE_NESTED=1 walks
    // it on the pages all the same (it stops at the first of them until the node answers as the account); without
    // it, larimerllc's approval is proposed at larimerllc by alice from the command line.
    if (process.env.SAME_SERVICE_NESTED === "1") {
        await step(alice, "holdings-three-deep", "alice › larimerllc › lholdings opens lholdings' Waiting page: the page is larimerllc's, alice's name nowhere on it; \"Approve and send\" (larimerllc's approval is the last it needs) brings larimerllc's own ask page, showing both", "page", async () => {
            const rows = asPerson("alice", "roles", "roles_of", { who: "alice" });
            const row = rows.find((r) => r.account === HOLD);
            check(row && row.via === "larimerllc" && row.level === "approve", `the registry's row for ${HOLD}: ${JSON.stringify(row)}`);
            await menu(alice);
            await enter(alice, "larimerllc");
            await enter(alice, HOLD);
            await alice.page.goto(`${HOME}/@auth-multi/#/${HOLD}/waiting/${held.id}`);
            await alice.page.waitForFunction(() => window.__home?.role?.path?.join(">") === "alice>larimerllc>lholdings", null, { timeout: T });
            const f = await holdPage(alice, held.id);
            const toldAs = await f.evaluate(async () => (await import("/common/common-lib.js")).account.ready);
            check(toldAs === "larimerllc", `${HOLD}'s page, three deep, is told "${toldAs}", not the rung below it (larimerllc)`);
            const body = await text(f.locator("body"));
            check(!/alice/i.test(body), `alice's name is on ${HOLD}'s page: ${body.slice(0, 400)}`);
            check(body.includes("The name on the deeds") && /carol/.test(body), `the page does not show carol's proposal: ${body.slice(0, 300)}`);
            const button = f.locator('[data-do="approve"]');
            check((await button.count()) === 1, `the page offers larimerllc no Approve: ${body.slice(0, 400)}`);
            label = await text(button);
            // (carol's is one of the two it needs: larimerllc's is the last, so the one press is the approval and the send.)
            check(label === "Approve and send", `the button says "${label}"`);
            llcHad = open().map((p) => p.id);
            await button.click();
            ask = await frameAt(alice, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
            const head = await text(ask.locator("h1"));
            const whole = await ask.locator("[data-whole] li").evaluateAll((items) => items.map((li) => `${li.dataset.action}: ${li.querySelector("b").textContent}`));
            check(head === "larimerllc sends by proposal", `the ask page's head: ${head}`);
            // THE WHOLE OF WHAT LARIMERLLC WOULD SEND: its approval at lholdings, then the send of lholdings' proposal.
            check(whole.length === 2 && whole[0].startsWith("auth-multi/approve") && whole[1].startsWith("auth-multi/sendPreApproved"), `the whole of it: ${JSON.stringify(whole)}`);
            // (auth-multi's own words for its actions. They name the proposal by number only: neither carries an account.)
            check(new RegExp(`Approve proposal ${held.id}\\b`).test(whole[0]), `the first headline is not auth-multi's own word for it: ${whole[0]}`);
            check(new RegExp(`Send approved proposal ${held.id}\\b`).test(whole[1]), `the second headline is not auth-multi's own word for it: ${whole[1]}`);
            check(alice.page.frames().filter((x) => x.url().startsWith(`https://auth-multi.${root}/ask.html`)).length === 1, "more than one ask page is up");
            check(open().every((p) => llcHad.includes(p.id)) && openAt(HOLD, "carol").find((p) => p.id === held.id).approvals === 1, "something was sent before alice answered");
            return `the registry gives alice ${HOLD} through larimerllc; the page is told "${toldAs}"; the word alice is not on it; its button says "${label}". After it: larimerllc's ask page alone, showing "${whole[0]}" and "${whole[1]}"; nothing sent yet`;
        });

        await step(alice, "holdings-approval-proposed", "alice says why: one proposal at larimerllc, signed by alice, to approve at lholdings and send; the page says it waits, not that it is approved or sent", "page", async () => {
            await ask.fill("#reason", "Carol's name for it is right");
            await ask.click('[data-do="continue"]');
            const made = await until("the proposal at larimerllc", open, (all) => all.some((p) => !llcHad.includes(p.id)), 45000);
            const fresh = made.filter((p) => !llcHad.includes(p.id));
            check(fresh.length === 1, `${fresh.length} proposals were made at larimerllc: ${JSON.stringify(fresh.map((p) => p.id))}`);
            inner = fresh[0];
            check(inner.proposer === "alice" && isThePair(inner), `the proposal: ${JSON.stringify(inner).slice(0, 400)}`);
            const f = await frame(alice, "auth-multi", async (f) => (await f.locator("#said").count()) > 0, `${HOLD}'s page saying what became of the approval`);
            const notice = await text(f.locator("#said"));
            const kind = await f.locator("#said").getAttribute("data-kind");
            check(kind === "proposed" && /^Proposed for larimerllc\b.*waiting for approval/.test(notice), `the page says "${notice}" (kind ${kind})`);
            const body = await text(f.locator("body"));
            check(!/Approved\.|Approved and sent|Not done|Not sent|proposed:/.test(body), `the page says "${/Approved\.|Approved and sent|Not done[^.]*|Not sent[^.]*|proposed:/.exec(body)?.[0]}" after an approval that was only proposed`);
            const now = openAt(HOLD, "carol").find((p) => p.id === held.id);
            check(now && now.approvals === 1 && !now.complete, `${HOLD}'s proposal changed: ${JSON.stringify(now).slice(0, 200)}`);
            return `proposal ${inner.id} at larimerllc by alice: larimerllc → auth-multi::approve(${held.id}), then larimerllc → auth-multi::sendPreApproved(${held.id}); 1 of 2 approvals. ${HOLD}'s page says "${notice}"; its proposal ${held.id} still has 1 of 2`;
        });

    } else {
        await step(null, "", "alice proposes, at larimerllc, that larimerllc approve carol's proposal at lholdings and send it (what \"Approve and send\" on lholdings' page would propose)", "command line", async () => {
            const rows = asPerson("alice", "roles", "roles_of", { who: "alice" });
            const row = rows.find((r) => r.account === HOLD);
            check(row && row.via === "larimerllc" && row.level === "approve", `the registry's row for ${HOLD}: ${JSON.stringify(row)}`);
            llcHad = open().map((p) => p.id);
            // (Both of larimerllc's actions carry the proposal's number and nothing else.)
            const number = pack("id", String(held.id));
            push("alice", { sender: "alice", service: "auth-multi", method: "propose", data: { account: "larimerllc", actions: ["approve", "sendPreApproved"].map((method) => ({ sender: "larimerllc", service: "auth-multi", method, rawData: number })), reason: "Carol's name for it is right", lifetime: null } });
            inner = (await until("the proposal at larimerllc", open, (all) => all.some((p) => !llcHad.includes(p.id)), 45000)).find((p) => !llcHad.includes(p.id));
            check(inner.proposer === "alice" && isThePair(inner), `the proposal: ${JSON.stringify(inner).slice(0, 400)}`);
            const now = openAt(HOLD, "carol").find((p) => p.id === held.id);
            check(now && now.approvals === 1 && !now.complete, `${HOLD}'s proposal changed: ${JSON.stringify(now).slice(0, 200)}`);
            return `the registry gives alice ${HOLD} through larimerllc. Proposal ${inner.id} at larimerllc by alice: larimerllc → auth-multi::approve(${held.id}), then larimerllc → auth-multi::sendPreApproved(${held.id}); 1 of 2 approvals; ${HOLD}'s proposal ${held.id} still has 1 of 2. Signed by alice with her key file: entering ${HOLD} through larimerllc does not work in the browser yet (the node still answers a page as the person, and ${HOLD} knows only larimerllc and carol)`;
        });
    }

    await step(bob, "bob-approves-for-llc", 'bob presses "Approve and send" at larimerllc: ONE transaction of his own, in which larimerllc approves lholdings\' proposal and sends it; lholdings has the name carol typed', "page", async () => {
        const f = await waitingPage(bob, inner.id);
        // (Both of larimerllc's actions are described, each in its service's own words.)
        const says = (await f.locator(".says").allInnerTexts()).map((one) => one.replace(/\s+/g, " ").trim());
        check(says.length === 2, `bob's page describes ${says.length} action(s) of proposal ${inner.id}, not its two`);
        const before = asks("profiles", `{ profile(account: "${HOLD}") { displayName } }`).profile;
        check(before?.displayName !== HNAME, "the name is on the chain before anybody sent it");
        await approveAndSend(bob, inner.id);
        // larimerllc's proposal ended as sent, BY BOB (who pressed, and paid);
        const mine = (await until(`proposal ${inner.id} in larimerllc's history`, history, (all) => all.some((h) => h.id === inner.id && h.outcome === "executed"), 60000)).find((h) => h.id === inner.id);
        check(mine.by === "bob", `proposal ${inner.id} at larimerllc was sent by ${mine.by}`);
        // and in the same transaction lholdings' own: approved by carol and larimerllc, sent BY LARIMERLLC, which is
        // one of lholdings' people (bob is not, and could not have sent it himself).
        const theirs = (await until(`proposal ${held.id} in ${HOLD}'s history`, () => asPerson("carol", "auth-multi", "history", { account: HOLD }), (all) => all.some((h) => h.id === held.id), 60000)).find((h) => h.id === held.id);
        check(theirs.outcome === "executed" && theirs.by === "larimerllc", `${HOLD}'s proposal ended as ${theirs.outcome}, by ${theirs.by}`);
        check(theirs.approved.map((a) => a.member ?? a).sort().join(",") === "carol,larimerllc", `${HOLD}'s proposal was approved by ${JSON.stringify(theirs.approved)}`);
        check(!openAt(HOLD, "carol").some((p) => p.id === held.id), `${HOLD}'s proposal ${held.id} is still open`);
        const profile = await until(`${HOLD}'s profile`, () => asks("profiles", `{ profile(account: "${HOLD}") { displayName bio } }`).profile, (x) => x?.displayName === HNAME, 60000);
        return `bob read: "${says.map((one) => one.slice(0, 120)).join('" and "')}". Proposal ${inner.id} at larimerllc: executed, sent by bob. Proposal ${held.id} at ${HOLD}: approved by carol and larimerllc, executed, sent by larimerllc in bob's transaction. ${HOLD}'s profile on the chain: "${profile.displayName}"`;
    });

    await step(carol, "holdings-sent", "carol opens lholdings' Waiting page: her proposal is under Done as sent, and nothing is left for her to press", "page", async () => {
        await homeAsSelf(carol);
        await carol.page.goto(`${HOME}/@auth-multi/#/${HOLD}/waiting`);
        const f = await frame(carol, "auth-multi", async (f) => (await f.locator(`.prow[data-closed="${held.id}"]`).count()) > 0, `${HOLD}'s Waiting, with proposal ${held.id} under Done`);
        const done = f.locator(`.prow[data-closed="${held.id}"]`);
        const line = await text(done.locator(".nm b"));
        check((await done.getAttribute("data-outcome")) === "executed" && /^Sent\b/.test(line), `under Done the page says of proposal ${held.id}: "${line}" (${await done.getAttribute("data-outcome")})`);
        const left = await f.locator(`[data-proposal="${held.id}"], [data-do="send"], [data-do="approve"]`).count();
        check(left === 0, `the page still offers something for proposal ${held.id}`);
        const closed = asPerson("carol", "auth-multi", "history", { account: HOLD }).find((h) => h.id === held.id);
        check(closed?.outcome === "executed", `it ended as ${closed?.outcome}`);
        await carol.page.waitForTimeout(2000);
        return `${HOLD}'s page, as carol: "${line}"; proposal ${held.id}: executed, approved by ${closed.approved.map((a) => a.member ?? a).sort().join(" and ")}`;
    });
    // ---------------------------------------------------------------- part 6: the people of an account change
    // auth-multi's client plugin tells its views `roles_members_changed` {account} for every member change it is
    // sent. bob's People page, left alone, follows it. (alice, acting as
    // larimerllc with the Profile form open, is told she no longer is, without pressing anything.)
    const peopleOf = (f) => f.locator(".prow[data-member]").evaluateAll((rows) => rows.map((r) => r.dataset.member).sort().join(","));
    const member = (account) => ({ account, key_service: "", key: "", level: "approve", label: "" });
    /** bob proposes larimerllc's people, carol approves and sends (her own transaction): all from the terminal and the command line. */
    const setPeople = async (names, reason) => {
        const id = Number(execFileSync(`${DEMO}/clpsi.sh`, ["bob", "call", "auth-multi", "propose_set_record", JSON.stringify({ account: "larimerllc", members: names.map(member), needed: 2, control: 2, public: false, lifetime: 604800, reason })], { encoding: "utf8" }).trim().split("\n").pop());
        check(Number.isInteger(id) && id > 0, `the proposal's number: ${id}`);
        asPerson("carol", "auth-multi", "approve", { id });
        push("carol", { sender: "carol", service: "auth-multi", method: "sendPreApproved", data: { id } });
        await until("larimerllc's new people", () => asPerson("bob", "auth-multi", "record", { account: "larimerllc" }), (r) => r.members.map((m) => m.account).sort().join(",") === [...names].sort().join(","), 45000);
        return id;
    };
    let peoplePage;
    await step(bob, "bob-people", "bob has larimerllc's People page open: alice, bob and carol", "page", async () => {
        await homeAsSelf(bob);
        await bob.page.goto(`${HOME}/@auth-multi/#/larimerllc/people`);
        peoplePage = await frame(bob, "auth-multi", async (f) => (await f.locator(".prow[data-member]").count()) >= 3, "larimerllc's People");
        check((await peopleOf(peoplePage)) === "alice,bob,carol", `the page lists ${await peopleOf(peoplePage)}`);
        await peoplePage.evaluate(() => (window.__sinceLoad = 1));
        return `the page lists ${await peopleOf(peoplePage)}`;
    });
    await step(alice, "alice-in-role-a-minute", "alice acts as larimerllc with the Profile form open for a minute: the wallet behind the top bar, which is refused the account's balance, asks again only now and then", "page", async () => {
        await menu(alice);
        await enter(alice, "larimerllc");
        await alice.page.click('a.app-row[data-open="profiles"]');
        await frame(alice, "profiles", async (f) => (await f.locator("#display-name").count()) > 0, "the Profile page");
        // (What the wallet's client plugin tells Home on the dock's own channel to it: counted in Home's page.)
        await alice.page.evaluate(() => { window.__walletSaid = 0; window.addEventListener("message", (e) => { if (e.data?.type === "CLIENT_PLUGIN_MESSAGE" && e.data.channel === "dock/tokens") window.__walletSaid++; }, true); });
        await alice.page.waitForTimeout(60000);
        const said = await alice.page.evaluate(() => window.__walletSaid);
        check(said <= 40, `the wallet's client plugin told Home ${said} things in a minute in a role: it asks without a pause`);
        check((await alice.page.evaluate(() => window.__home?.role?.account)) === "larimerllc", "alice is no longer in larimerllc after the minute");
        return `in 60 seconds as larimerllc the wallet's client plugin told Home ${said} thing(s) (it was tens of thousands before the host learnt to wait 2 to 60 seconds after a refusal). The Wallet still does not load for larimerllc`;
    });
    let out;
    await step(null, "", "bob and carol take alice out of larimerllc: bob proposes its people without her, carol approves, larimerllc sends", "command line", async () => {
        out = await setPeople(["bob", "carol"], "Alice steps out for a while");
        const rows = asPerson("alice", "roles", "roles_of", { who: "alice" });
        check(!rows.some((r) => r.account === "larimerllc"), `the registry still gives alice larimerllc: ${JSON.stringify(rows)}`);
        return `proposal ${out}: larimerllc → auth-multi::setRecord (bob, carol; 2 of 2), proposed by bob, approved by carol, sent by carol in a transaction of her own. The registry no longer gives alice larimerllc`;
    });
    await step(bob, "bob-people-follow", "bob's People page, which nobody touched, no longer lists alice: the account's service said its people changed", "page", async () => {
        await until("bob's page without alice", () => peopleOf(peoplePage), (list) => list === "bob,carol", 30000);
        check((await peoplePage.evaluate(() => window.__sinceLoad)) === 1, "the page was loaded again");
        return `the same page, not loaded again, lists ${await peopleOf(peoplePage)}`;
    });
    await step(alice, "alice-told-she-left", "alice, who was acting as larimerllc with the Profile form open and pressed nothing, is told she no longer is", "page", async () => {
            const notice = alice.page.locator("text=/You are no longer acting as larimerllc/");
            await notice.first().waitFor({ state: "visible", timeout: 30000 });
            const words = await text(notice.first());
            check(/You are no longer acting as larimerllc\. You are now yourself, alice\./.test(await text(alice.page.locator("body"))), `Home says: ${words}`);
            check(!alice.page.frames().some((x) => x.url().startsWith(`https://profiles.${root}/`)), "the Profile page is still framed under the notice");
            const shown = (await text(alice.page.locator("body"))).match(/You are no longer acting as larimerllc\.[^.]*\./)?.[0] ?? words;
            await alice.page.locator('button:text-is("OK")').first().click();
            await alice.page.waitForFunction(() => window.__home?.account === "alice" && !window.__home?.role, null, { timeout: T });
            const f = await frame(alice, "profiles", async (f) => (await f.locator("#display-name").count()) > 0, "the Profile page, as alice");
            const toldAs = await f.evaluate(async () => (await import("/common/common-lib.js")).account.ready);
            check(toldAs === "alice", `after OK the Profile page is told "${toldAs}"`);
            return `Home says "${shown}"; no app is framed under it. After OK the Profile page loads as ${toldAs}`;
        });
    await step(null, "", "bob and carol put alice back", "command line", async () => {
        const back = await setPeople(["alice", "bob", "carol"], "Alice is back");
        const rows = asPerson("alice", "roles", "roles_of", { who: "alice" });
        check(rows.some((r) => r.account === "larimerllc" && r.level === "approve"), `the registry does not give alice larimerllc again: ${JSON.stringify(rows)}`);
        await until("bob's page with alice", () => peopleOf(peoplePage), (list) => list === "alice,bob,carol", 30000);
        check((await peoplePage.evaluate(() => window.__sinceLoad)) === 1, "the page was loaded again");
        return `proposal ${back}: larimerllc's people are alice, bob, carol again (2 of 3); bob's page, still not loaded again, lists all three`;
    });
    // ---------------------------------------------------------------- part 7: the union's votes change
    // union-vote's client plugin says the same `roles_members_changed` {account} when a union's members or votes
    // change (setUnion, which only a motion that passed can send). The union's page listens for it on its channel
    // to its own app's client plugin and reads again: erin's open page follows with nothing pressed.
    const unionNow = () => unionAsks('{ union(account: "tradeunion") { totalVotes period members { account votes } } }').union;
    /** A motion that sets the union's votes, moved by dave (20 yes), voted yes by erin, carried out: all by command line. */
    const setVotes = async (votes, title) => {
        const had = motions().map((m) => m.id);
        const u = unionNow();
        const data = pack("union", "tradeunion", String(u.period), ...Object.entries(votes).map(([name, n]) => `${name}=${n}`));
        push("dave", { sender: "dave", service: "union-vote", method: "propose", data: { account: "tradeunion", title, voteYes: true, actions: [{ sender: "tradeunion", service: "union-vote", method: "setUnion", rawData: data }] } });
        const m = (await until("the motion", motions, (all) => all.some((x) => !had.includes(x.id)))).find((x) => !had.includes(x.id));
        push("erin", { sender: "erin", service: "union-vote", method: "vote", data: { id: m.id, yes: true } });
        await until("erin's vote", () => motions().find((x) => x.id === m.id), (x) => x.passed, 45000);
        push(null, { sender: "tradeunion", service: "union-vote", method: "execute", data: { id: m.id } });
        await until("the union's new votes", unionNow, (now) => Object.entries(votes).every(([name, n]) => now.members.find((x) => x.account === name)?.votes === n) && now.members.length === Object.keys(votes).length, 45000);
        return m.id;
    };
    const VOTES = { larimerllc: 12, dave: 20, erin: 16, franksons: 6, harborcoop: 6 };
    let unionPage;
    const erinRow = () => unionPage.locator('.uv-row[data-member="erin"]').getAttribute("data-votes");
    const ruleLine = async () => (await text(unionPage.locator("body"))).match(/\d+ members · \d+ votes · a motion passes at \d+/)?.[0] ?? "";
    await step(erin, "erin-union-open", "erin has the union's page open and leaves it alone: 60 votes, 16 of them hers", "page", async () => {
        await homeAsSelf(erin);
        await erin.page.goto(`${HOME}/@union-vote/?union=tradeunion`);
        unionPage = await frame(erin, "union-vote", async (f) => (await f.locator(".uv-row").count()) >= 5, "the union's page");
        const now = unionNow();
        check(now.totalVotes === 60 && now.members.find((m) => m.account === "erin").votes === 16, `the union: ${JSON.stringify(now)}`);
        check((await erinRow()) === "16", `the page gives erin ${await erinRow()} votes`);
        await unionPage.evaluate(() => (window.__sinceLoad = 1));
        // (The page's channel to its client plugin is open and the service's events are followed before anything changes.)
        await erin.page.waitForTimeout(3000);
        return `the page says "${await ruleLine()}" and gives erin ${await erinRow()} votes`;
    });
    await step(null, "", "the union gives erin one more vote, by a motion: dave moves it with his 20, erin votes yes, the union carries it out", "command line", async () => {
        const id = await setVotes({ ...VOTES, erin: 17 }, "One more vote for erin");
        const now = unionNow();
        check(now.totalVotes === 61, `the union's votes: ${now.totalVotes}`);
        return `motion ${id}: tradeunion → union-vote::setUnion (erin 17); the union has 61 votes now`;
    });
    await step(erin, "erin-union-follows", "erin's open page, which nobody touched, shows her 17 votes of 61: the union's service said its members changed", "page", async () => {
        await until("erin's 17 votes on her page", erinRow, (votes) => votes === "17", 30000);
        const line = await ruleLine();
        check(/5 members · 61 votes · a motion passes at 31/.test(line), `the page's rule line: ${line}`);
        check((await unionPage.evaluate(() => window.__sinceLoad)) === 1, "the page was loaded again");
        return `the same page, not loaded again, says "${line}" and gives erin ${await erinRow()} votes`;
    });
    await step(null, "", "the union takes the vote back, the same way; erin's page follows again", "command line", async () => {
        const id = await setVotes(VOTES, "Back to sixteen for erin");
        await until("erin's 16 votes on her page", erinRow, (votes) => votes === "16", 30000);
        const line = await ruleLine();
        check(/5 members · 60 votes · a motion passes at 31/.test(line), `the page's rule line: ${line}`);
        check((await unionPage.evaluate(() => window.__sinceLoad)) === 1, "the page was loaded again");
        return `motion ${id}: erin 16 again, 60 votes; erin's page, still not loaded again, says "${line}"`;
    });

    // ---------------------------------------------------------------- part 8: making an account public
    // Public = anyone signed in sees everything a member with View sees, in every app. The page says so where the
    // switch is, before anything is proposed, and auth-multi's plugin says so to whoever is asked to approve.
    // No account of the demo is public; nothing here leaves one public.
    const MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
    await step(bob, "bob-public-warned", "bob turns larimerllc's Public switch on: the page says what that opens before anything is saved; he cancels", "page", async () => {
        const before = (await open()).length;
        await homeAsSelf(bob);
        await bob.page.goto(`${HOME}/@auth-multi/#/larimerllc/people`);
        const f = await frame(bob, "auth-multi", async (f) => (await f.locator('button[role="switch"][aria-label="Public"]').count()) > 0, "larimerllc's People, with the Public switch");
        const toggle = f.locator('button[role="switch"][aria-label="Public"]');
        check((await toggle.getAttribute("aria-checked")) === "false", "larimerllc is public already");
        check((await f.locator("[data-public-warning]").count()) === 0, "a warning is up before the switch was touched");
        await toggle.click();
        const warned = await text(f.locator("[data-public-warning]"));
        check(warned.includes("This makes larimerllc public.") && warned.includes(MEANS), `under the switch: "${warned}"`);
        await f.click('[data-do="save"]');
        const confirm = await text(f.locator("[data-preview]"));
        check(/becomes public/.test(confirm) && confirm.includes(MEANS), `Save's confirmation: "${confirm}"`);
        await bob.page.screenshot({ path: `${BOARD}/social-rolesdemo-public-warned.png` }).catch(() => {});
        await f.locator(".acts button", { hasText: "Cancel" }).click();
        // (Cancel reads the account again and draws it as it is.)
        await until("the page as it was, after Cancel", () => f.locator("[data-public-warning], [data-preview]").count(), (n) => n === 0, 20000);
        check((await f.locator('button[role="switch"][aria-label="Public"]').getAttribute("aria-checked")) === "false", "cancelled, and the switch is still on");
        check((await open()).length === before, "cancelling proposed something");
        return `under the switch: "${warned}" Nothing was proposed: larimerllc has ${before} open proposals, as before.`;
    });
    await step(alice, "alice-asked-public", "bob proposes it from the terminal; alice, asked to approve, reads the same words on the proposal; bob withdraws it", "page", async () => {
        const id = Number(execFileSync(`${DEMO}/clpsi.sh`, ["bob", "call", "auth-multi", "propose_set_record", JSON.stringify({ account: "larimerllc", members: ["alice", "bob", "carol"].map(member), needed: 2, control: 2, public: true, lifetime: 604800, reason: "The auditors start on Monday" })], { encoding: "utf8" }).trim().split("\n").pop());
        check(Number.isInteger(id) && id > 0, `the proposal's number: ${id}`);
        let said;
        try {
            await homeAsSelf(alice);
            const f = await waitingPage(alice, id);
            said = await text(f.locator("[data-caution]").first());
            check(said.includes("larimerllc would be public.") && said.includes(MEANS), `the proposal's caution: "${said}"`);
        } finally {
            execFileSync(`${DEMO}/clpsi.sh`, ["bob", "call", "auth-multi", "withdraw", JSON.stringify({ id })], { encoding: "utf8" });
        }
        const record = asPerson("bob", "auth-multi", "record", { account: "larimerllc" });
        check(record.public === false, `larimerllc's record says public: ${record.public}`);
        check(!(await open()).some((p) => p.id === id), `proposal ${id} is still open after bob withdrew it`);
        return `proposal ${id} (proposed by bob from the terminal, withdrawn by him after): alice's page says "${said}" larimerllc is not public.`;
    });
    await step(erin, "erin-menu-not-public", "no account of the demo is public: erin's menu says nothing of the kind about tradeunion", "page", async () => {
        await homeAsSelf(erin);
        await erin.page.click("#me");
        const row = erin.page.locator('[data-role-enter="tradeunion"]');
        await row.waitFor({ state: "visible", timeout: T });
        const words = await text(row);
        check(!/public/i.test(words), `the menu's row says: ${words}`);
        return `the menu's row: "${words}"`;
    });
    ended = `Walked ${new Date().toISOString().slice(0, 16).replace("T", " ")} UTC: all ${told.length} steps passed`;
} catch (e) {
    ended = `Walked ${new Date().toISOString().slice(0, 16).replace("T", " ")} UTC: STOPPED at step ${told.length} (${e.message})`;
    for (const p of [alice, bob, dave, erin, ...people].filter(Boolean)) {
        console.log(`--- ${p.name}: ${p.page.url()}`);
        for (const f of p.page.frames()) console.log("    frame", f.url().slice(0, 120), "|", (await text(f.locator("body"))).slice(0, 400));
        for (const line of p.log.filter((l) => /error|http [45]|refus|not /i.test(l) && !/worker-/.test(l)).slice(-14)) console.log("    log:", line.slice(0, 400));
    }
}
writeStory(ended);
console.log(ended);
// What the browsers' consoles said, counted (every person's, the whole walk).
{
    const lines = [alice, bob, dave, erin, ...people].filter(Boolean).flatMap((p) => p.log);
    const counted = [/rolesHookAuth->render failed/, /Unrecognized call/, /Supervisor rejected postMessage/, /console\.error/].map((re) => `${lines.filter((l) => re.test(l)).length} × ${re.source}`);
    console.log(`Console: ${counted.join("; ")}`);
    const kinds = new Map();
    for (const l of lines.filter((l) => /console\.error/.test(l))) kinds.set(l.replace(/[0-9a-f]{8,}|\d+/g, "#").slice(0, 160), (kinds.get(l.replace(/[0-9a-f]{8,}|\d+/g, "#").slice(0, 160)) ?? 0) + 1);
    for (const [k, c] of [...kinds].sort((a, b) => b[1] - a[1]).slice(0, 12)) console.log(`    ${c} × ${k}`);
}
await browser.close();
process.exit(told.some((s) => s.failed) || /STOPPED/.test(ended) ? 1 : 0);
