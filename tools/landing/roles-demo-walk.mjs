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
//   "Approve and send": his approval is his transaction, the send is larimerllc's own, with no signature.
// PART 2, the owner's story: larimerllc moves, at tradeunion (a union that votes), to pay the printer 500 PSI.
//   The proposal is pushed from the command line as alice (a Wallet send made as a role account is not there yet);
//   everything after it is pressed on the pages: bob approves and sends (the motion opens with larimerllc's 12 votes),
//   dave votes yes (32 of 60), dave presses "Send it now" (tradeunion's own send, no signature), the printer is paid.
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
<html lang="en"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>The roles demo, walked</title></head>
<body style="font:16px/1.5 -apple-system,Segoe UI,Helvetica,Arial,sans-serif;max-width:1000px;margin:0 auto;padding:24px;color:#1b1f24;background:#fff">
<h1 style="margin:0 0 4px">The roles demo, walked</h1>
<p style="color:#555;margin:0 0 16px">A live chain (https://home.${esc(root)}), the real Home, each person in a headless browser of their own, signed in with a key file. ${esc(ended)}. Every picture is of the real pages on real data: there is no sample data in this walk. The mark on each step says how the step was DRIVEN.</p>
<p style="margin:0 0 8px"><b>The cast.</b> alice, bob, carol: the three approvers of <b>larimerllc</b> (2 of 3 must approve). <b>tradeunion</b>: a union that acts by vote: larimerllc 12 votes, dave 20, erin 16, franksons 6, harborcoop 6; a motion passes at 31 of 60. The printer is paid.</p>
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
        if (f && (await ready(f).catch(() => false))) return f;
        if (Date.now() > end) throw new Error(`${p.name}: ${what} did not show: ${(await text(p.page.locator("body"))).slice(0, 300)}`);
        await p.page.waitForTimeout(300);
    }
};
const waitingPage = async (p, id) => {
    await p.page.goto(`${HOME}/`);
    await p.page.goto(`${HOME}/@auth-multi/#/larimerllc/waiting${id ? `/${id}` : ""}`);
    return frame(p, "auth-multi", async (f) => (await f.locator('#tab[data-tab="waiting"]').count()) > 0 && (id ? (await f.locator('[data-do="approve"], [data-do="send"], [data-do="withdraw"]').count()) > 0 : (await f.locator("[data-proposal], [data-card]").count()) > 0), `larimerllc's Waiting${id ? ` (proposal ${id})` : ""}`);
};
const menu = async (p) => {
    await p.page.goto(`${HOME}/`);
    await p.page.waitForSelector("#me", { timeout: T });
    await p.page.click("#me");
    await p.page.waitForSelector('[data-role-enter="larimerllc"]', { timeout: T });
    return text(p.page.locator('[data-role-enter="larimerllc"]'));
};
/** bob presses the one button of a proposal that lacks one approval: his approval, then the account's own send. */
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
let ended = "";
try {
    alice = await castMember("alice");
    await step(alice, "alice-roles", "alice signs in with her key file; her account menu lists the shared account she may act as", "page", async () => {
        const row = await menu(alice);
        check(/larimerllc/.test(row) && /Approve/.test(row), `the menu's row says: ${row}`);
        const rows = asPerson("alice", "roles", "roles_of", { who: "alice" });
        check(rows.some((r) => r.account === "larimerllc" && r.level === "approve"), `the registry says ${JSON.stringify(rows)}`);
        return `the registry gives alice ${rows.map((r) => `${r.account} (${r.level}${r.via ? `, through ${r.via}` : ""})`).join(", ")}; the menu's row: "${row}"`;
    });

    await step(alice, "alice-enters", "alice enters larimerllc: Home's bar says whom she acts as", "page", async () => {
        await alice.page.click('[data-role-enter="larimerllc"]');
        await alice.page.waitForFunction(() => window.__home?.role?.account === "larimerllc", null, { timeout: T });
        const role = await alice.page.evaluate(() => window.__home.role);
        check(role.level === "approve" && role.path.join(">") === "alice>larimerllc", `Home's role: ${JSON.stringify(role)}`);
        return `Home acts for ${role.path.join(" › ")} (${role.level})`;
    });

    const before = open().map((p) => p.id);
    let ask;
    await step(alice, "alice-asked-why", "alice saves larimerllc's Profile; larimerllc's own service asks why, on its own page, showing the whole of what would be sent", "page", async () => {
        // (Opened from Home's own list: the role is held by the page; a reload is alice herself again.)
        await alice.page.click('a.app-row[data-open="profiles"]');
        const f = await frame(alice, "profiles", async (f) => (await f.locator("#display-name").count()) > 0, "the Profile page");
        check((await alice.page.evaluate(() => window.__home?.role?.account)) === "larimerllc", "Home is no longer acting as larimerllc");
        await f.fill("#display-name", NAME);
        await f.fill("#bio", "Three partners, two signatures.");
        await f.click("#save");
        ask = await frameAt(alice, `https://auth-multi.${root}/ask.html`, async (f) => (await f.locator("#reason").count()) > 0, "auth-multi's ask page");
        const head = await text(ask.locator("h1"));
        const rule = await text(ask.locator("[data-rule]"));
        const whole = await ask.locator("[data-whole] li").evaluateAll((items) => items.map((li) => `${li.dataset.action}: ${li.querySelector("b").textContent}`));
        check(head === "larimerllc sends by proposal", `the ask page's head: ${head}`);
        check(/^2 of its 3 approvers must approve/.test(rule), `its rule: ${rule}`);
        check(whole.length >= 1 && whole.every((w) => w.startsWith("profiles/")), `the whole of it: ${JSON.stringify(whole)}`);
        check(open().every((p) => before.includes(p.id)), "a proposal was made before alice answered");
        return `nothing sent yet (the chain has no new proposal). The page shows: "${rule}" and ${whole.map((w) => `"${w}"`).join(", ")}`;
    });

    let first;
    await step(alice, "alice-proposed", "alice says why and goes on: the proposal is her own signed transaction; her Waiting tab has it", "page", async () => {
        await ask.fill("#reason", "Our registered name, for everybody who pays us");
        await ask.click('[data-do="continue"]');
        const made = await until("alice's proposal", open, (all) => all.some((p) => !before.includes(p.id)), 45000);
        first = made.find((p) => !before.includes(p.id));
        check(first.proposer === "alice" && first.reason === "Our registered name, for everybody who pays us", `the proposal: ${JSON.stringify(first).slice(0, 300)}`);
        check(first.approvals === 1 && first.approvals_needed === 2 && !first.complete, `its approvals: ${first.approvals} of ${first.approvals_needed}`);
        check(first.actions.every((a) => a.sender === "larimerllc" && a.service === "profiles"), `its actions: ${JSON.stringify(first.actions.map((a) => `${a.sender}>${a.service}::${a.method}`))}`);
        await alice.page.waitForTimeout(2500);
        const f = await waitingPage(alice);
        await f.locator(`[data-proposal="${first.id}"]`).waitFor({ timeout: T });
        return `proposal ${first.id} by alice: ${first.actions.map((a) => `larimerllc → ${a.service}::${a.method}`).join(", ")}; 1 of 2 approvals (alice's came with it); bob or carol can approve`;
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

    await step(bob, "bob-approved-sent", 'bob presses "Approve and send": his approval is his transaction; the send is larimerllc\'s own, with no signature, and larimerllc pays for it', "page", async () => {
        await approveAndSend(bob, first.id);
        const closed = await until(`proposal ${first.id} in larimerllc's history`, history, (all) => all.some((h) => h.id === first.id), 60000);
        const mine = closed.find((h) => h.id === first.id);
        check(mine.outcome === "executed", `it ended as ${mine.outcome}`);
        check(mine.approved.map((a) => a.member).join(",") === "alice,bob", `approved by ${JSON.stringify(mine.approved)}`);
        await bob.page.waitForTimeout(2500);
        return `proposal ${first.id}: ${mine.outcome}, approved by ${mine.approved.map((a) => a.member).join(" and ")}`;
    });

    await step(alice, "llc-has-its-name", "larimerllc's Profile on the chain is what alice wrote: the shared account acted. alice's Waiting tab files the proposal under Done", "page", async () => {
        const profile = asks("profiles", '{ profile(account: "larimerllc") { displayName bio } }').profile;
        check(profile?.displayName === NAME, `larimerllc's profile on the chain: ${JSON.stringify(profile)}`);
        const f = await waitingPage(alice);
        await f.locator(`[data-closed="${first.id}"][data-outcome="executed"]`).waitFor({ timeout: T });
        return `profiles says larimerllc's display name is "${profile.displayName}" ("${profile.bio}"). (The Profile PAGE opened as larimerllc still shows the person's own form: an app's page is not told the role account yet.)`;
    });

    // ---------------------------------------------------------------- part 2
    const known = motions().map((m) => m.id);
    const printerBefore = psiOf("printer");
    let second;
    await step(null, "", "alice proposes, as larimerllc, to open the motion \"Pay the printer\" (500 PSI) at tradeunion, with larimerllc's yes", "command line", async () => {
        const had = open().map((p) => p.id);
        const motion = pack("motion", "tradeunion", "Pay the printer", "yes", "tokens", "transfer", pack("transfer", "tradeunion", "printer", "5000000", "Pay the printer"));
        push("alice", { sender: "alice", service: "auth-multi", method: "propose", data: { account: "larimerllc", reason: "The printer's invoice for the spring leaflets", lifetime: null, actions: [{ sender: "larimerllc", service: "union-vote", method: "propose", rawData: motion }] } });
        second = (await until("the proposal", open, (all) => all.some((p) => !had.includes(p.id)))).find((p) => !had.includes(p.id));
        return `proposal ${second.id}, signed by alice with her key file: larimerllc → union-vote::propose(tradeunion, "Pay the printer", [tradeunion → tokens::transfer 500 PSI to printer], yes). A Wallet send made AS a role account is not in Home yet.`;
    });

    await step(bob, "bob-reads-motion", "bob reads it: the union's own service describes what larimerllc would do there", "page", async () => {
        const f = await waitingPage(bob, second.id);
        const says = await text(f.locator(".says"));
        check(/Pay the printer/.test(says) && /union-vote/.test(says), `the description: ${says}`);
        return `"${says.slice(0, 200)}"`;
    });

    let motion;
    await step(bob, "bob-sent-motion-open", 'bob presses "Approve and send": larimerllc opens the motion at the union, with its 12 votes for', "page", async () => {
        await approveAndSend(bob, second.id);
        const now = await until("the motion at tradeunion", motions, (all) => all.some((m) => !known.includes(m.id)), 60000);
        motion = now.find((m) => !known.includes(m.id));
        check(motion.proposer === "larimerllc" && motion.title === "Pay the printer" && motion.yes === 12 && motion.total === 60 && !motion.passed, `the motion: ${JSON.stringify(motion)}`);
        await bob.page.waitForTimeout(2500);
        return `motion ${motion.id} "${motion.title}", moved by ${motion.proposer}: ${motion.yes} of ${motion.total} votes yes, not passed`;
    });

    dave = await castMember("dave");
    const motionPage = async (p) => {
        await p.page.goto(`${HOME}/`);
        await p.page.goto(`${HOME}/@union-vote/?motion=${motion.id}`);
        return frame(p, "union-vote", async (f) => (await f.locator(`.uv-body[data-motion="${motion.id}"]`).count()) > 0, `motion ${motion.id} on the union's page`);
    };
    await step(dave, "dave-reads-motion", "dave, a member of the union with 20 votes, opens the motion", "page", async () => {
        const f = await motionPage(dave);
        const body = await text(f.locator(".uv-body"));
        check(/Pay the printer/.test(body), `the motion's page: ${body.slice(0, 300)}`);
        check(psiOf("printer") === printerBefore, "the printer was paid before the vote");
        return `the page: "${body.slice(0, 220)}"`;
    });

    await step(dave, "dave-voted-passed", "dave votes yes: 32 of 60, the motion has passed", "page", async () => {
        const f = frameOf(dave.page, "union-vote");
        await f.click('[data-act="vote-yes"]');
        const m = await until("dave's vote", () => motions().find((x) => x.id === motion.id), (x) => x.yes === 32, 60000);
        check(m.passed && m.state === "open", `the motion: ${JSON.stringify(m)}`);
        check(psiOf("printer") === printerBefore, "the printer was paid before the motion was carried out");
        await motionPage(dave);
        await dave.page.waitForTimeout(1500);
        return `motion ${m.id}: ${m.yes} of ${m.total} yes, passed, not carried out yet; the printer still has ${printerBefore.toFixed(4)} PSI`;
    });

    await step(dave, "dave-carried-out", 'dave presses "Send it now": the union\'s own send, with no signature, paid by the union; the printer has 500 PSI more', "page", async () => {
        const f = frameOf(dave.page, "union-vote");
        await f.click('[data-act="execute"]');
        const m = await until("the motion carried out", () => motions().find((x) => x.id === motion.id), (x) => x.state === "executed", 60000);
        const after = psiOf("printer");
        check(Math.abs(after - printerBefore - 500) < 0.00005, `the printer had ${printerBefore}, has ${after}`);
        await motionPage(dave);
        await dave.page.waitForTimeout(1500);
        return `motion ${m.id}: ${m.state}; the printer had ${printerBefore.toFixed(4)} PSI, has ${after.toFixed(4)}`;
    });

    erin = await castMember("erin");
    await step(erin, "erin-sees", "erin, who did not vote, sees what her union did", "page", async () => {
        await erin.page.goto(`${HOME}/@union-vote/?union=tradeunion`);
        const f = await frame(erin, "union-vote", async (f) => (await f.locator(`[data-motion="${motion.id}"]`).count()) > 0, "the union's page");
        const row = await text(f.locator(`[data-motion="${motion.id}"]`).first());
        check(/Carried out/.test(row), `the motion's row: ${row}`);
        return `the union's page: "${row}"`;
    });
    ended = `Walked ${new Date().toISOString().slice(0, 16).replace("T", " ")} UTC: all ${told.length} steps passed`;
} catch (e) {
    ended = `Walked ${new Date().toISOString().slice(0, 16).replace("T", " ")} UTC: STOPPED at step ${told.length} (${e.message})`;
    for (const p of [alice, bob, dave, erin].filter(Boolean)) {
        console.log(`--- ${p.name}: ${p.page.url()}`);
        for (const f of p.page.frames()) console.log("    frame", f.url().slice(0, 120), "|", (await text(f.locator("body"))).slice(0, 400));
        for (const line of p.log.filter((l) => /error|http [45]|refus|not /i.test(l) && !/worker-/.test(l)).slice(-14)) console.log("    log:", line.slice(0, 400));
    }
}
writeStory(ended);
console.log(ended);
await browser.close();
process.exit(told.some((s) => s.failed) ? 1 : 0);
