// THE PAGES' WALK, ON DUMMY HOOKS. Union Vote's site (../site) in a headless browser, with the network played by
// this script: nothing is listened on and nothing leaves the machine (every request of the page is answered here,
// by `route`). What the query service and the plugin would answer comes from a small model below that keeps the
// service's own rule (yes votes x 2 > all votes). It checks what the pages DRAW and SEND; the service, the query
// service and the plugin are checked by their own tests, and a live node by a later walk.
//
//   cd <a directory with node_modules/playwright-core> && node <this file> [site-dir]
//   SHOTS=<dir> for the pictures; CHROME=<path> for another browser.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const here = path.dirname(fileURLToPath(import.meta.url));
const SITE = path.resolve(process.argv[2] ?? path.join(here, "../site"));
const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "union-vote-walk");
fs.mkdirSync(SHOTS, { recursive: true });
const ROOT = "uvwalk.localhost";
const APP = `https://union-vote.${ROOT}`;
const HOME = `https://home.${ROOT}`;
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

// ---------------------------------------------------------------- the model

const NOW = () => Math.floor(Date.now() / 1000);
const iso = (s) => new Date(s * 1000).toISOString().replace(".000Z", "Z");
const union = { account: "tradeunion", period: 3 * 86400, changes: 1, changed: NOW() - 86400 * 30, members: [["larimerllc", 12], ["dave", 20], ["erin", 16], ["franksons", 6], ["harborcoop", 6]].map(([account, votes]) => ({ account, votes })) };
const motions = [];
/**
 * The chain's head, and the node being a block behind: while `behind.on`, a question is answered as of the block
 * before (with erin's votes of then) UNLESS it asks for the head's block or later (`Psibase-At-Least-Block`),
 * which the node waits for. `floors`: what each question of the query service asked for ("" for nothing).
 */
const chain = { block: 100 };
const behind = { on: false, votes: 0, floors: [] };
const sent = []; // what the pages sent through the plugin
const open = (proposer, title, votes = [], age = 3600) => (motions.push({ id: motions.length + 11, account: union.account, proposer, title, actions: [{ sender: union.account, service: "tokens", method: "credit", rawData: "00ff" }], votes: votes.map(([member, yes]) => ({ member, yes, when: NOW() - 60 })), opened: NOW() - age, closes: NOW() - age + union.period, state: "open", ended: 0 }), motions.at(-1));
const view = (m) => {
    const total = union.members.reduce((n, x) => n + x.votes, 0);
    const held = (yes) => union.members.filter((x) => m.votes.some((v) => v.member === x.account && v.yes === yes)).reduce((n, x) => n + x.votes, 0);
    const [yes, no] = [held(true), held(false)];
    const over = m.state === "open" && NOW() >= m.closes;
    return { ...m, opened: iso(m.opened), closes: iso(m.closes), yes: String(yes), no: String(no), total: String(total), needed: String(Math.floor(total / 2) + 1), passed: m.state === "executed" || yes * 2 > total, cannotPass: (total - no) * 2 <= total, executed: m.state === "executed", closed: m.state !== "open" || over, state: over ? "expired" : m.state, ended: m.state === "open" ? null : iso(m.ended), secondsLeft: m.state === "open" ? Math.max(0, m.closes - NOW()) : 0, id: String(m.id), votes: m.votes.map((v) => ({ ...v, when: iso(v.when), votes: union.members.find((x) => x.account === v.member)?.votes ?? 0 })), notVoted: union.members.filter((x) => !m.votes.some((v) => v.member === x.account)) };
};
const unionView = () => {
    const total = union.members.reduce((n, x) => n + x.votes, 0);
    return { ...union, totalVotes: String(total), needed: String(Math.floor(total / 2) + 1), governed: true, changed: iso(union.changed) };
};
/** The text queries the pages make, answered from the model (by the root fields they name). */
const answer = (query) => {
    const data = {};
    const arg = (field, name) => new RegExp(`${field}\\(${name}: "([^"]*)"`).exec(query)?.[1];
    if (/\bunion\(/.test(query)) data.union = arg("union", "account") === union.account ? unionView() : null;
    if (/\bmotion\(/.test(query)) data.motion = ((m) => (m ? view(m) : null))(motions.find((m) => String(m.id) === arg("motion", "id")));
    if (/\bmotionsOf\(/.test(query)) data.motionsOf = arg("motionsOf", "account") === union.account ? motions.map(view).reverse() : [];
    if (/\bawaiting\(/.test(query)) data.awaiting = ((who) => (union.members.some((x) => x.account === who) ? motions.filter((m) => m.state === "open" && NOW() < m.closes && !m.votes.some((v) => v.member === who)).map(view).reverse() : []))(arg("awaiting", "member"));
    if (/\bunionsOf\(/.test(query)) data.unionsOf = union.members.some((x) => x.account === arg("unionsOf", "member")) ? [unionView()] : [];
    return { data };
};
/** The plugin's `api`, as the pages call it. */
const plugin = ({ method, params, user }) => {
    sent.push({ method, params, user });
    const m = motions.find((x) => x.id === Number(params[method === "execute" ? 1 : 0]));
    // In a role the host turns every send into a proposal and answers it as NOT sent, kind `proposed`: nothing changes.
    if (model.inRole && ["vote", "execute", "close"].includes(method)) return { error: `proposed: Proposed for ${model.inRole} — waiting for approval` };
    switch (method) {
        case "describe":
            return { value: m.actions.map((a) => ({ service: a.service, method: a.method, headline: "Pay 500 psi to printer", detail: null })) };
        case "seats":
            return { value: params[1].map((member) => (member === "larimerllc" && model.llcDeciding ? { member, state: "deciding", headline: "1 more manager needed", service: "auth-multi", link: "/?waiting=7" } : { member, state: "none", headline: null, service: null, link: null })) };
        case "vote":
            if (!union.members.some((x) => x.account === user)) return { error: "not authorized: only a member of the union" };
            if (m.votes.some((v) => v.member === user)) return { error: "already voted" };
            m.votes.push({ member: user, yes: params[1], when: NOW() });
            return { value: null };
        case "execute":
            if (!view(m).passed) return { error: "the motion has not passed" };
            if (model.sendFails) return { error: model.sendFails === true ? "tradeunion has no fuel left" : model.sendFails };
            (m.state = "executed"), (m.ended = NOW());
            return { value: null };
        case "close":
            (m.state = NOW() >= m.closes ? "expired" : "withdrawn"), (m.ended = NOW());
            return { value: null };
        case "ask-said":
            // (The real plugin packs the record; the walk only needs bytes that say the same.)
            return { value: [...new TextEncoder().encode(JSON.stringify({ title: params[0], voteYes: params[1] }))] };
        default:
            return { error: `no such method: ${method}` };
    }
};
const model = { user: null, llcDeciding: false, sendFails: false, inRole: null };

// --------------------------------------------------------------- the browser

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const HOME_PAGE = `<!doctype html><meta charset="utf-8"><title>Home (the walk's)</title><body style="margin:0;background:#222">
<iframe id="ask" style="width:100%;height:100vh;border:0"></iframe><script>
const frame = document.getElementById("ask"); window.heard = [];
addEventListener("message", (e) => {
  if (e.origin !== "${APP}" || e.data?.dock !== 1) return;
  window.heard.push(e.data);
  const to = (m) => frame.contentWindow.postMessage({ dock: 1, ...m }, "${APP}");
  if (e.data.type === "wrap-ready") to({ type: "wrap-whole", account: "tradeunion", parent: window.PARENT, actions: [{ sender: "tradeunion", service: "tokens", method: "credit", rawData: "00ff" }] });
  if (e.data.type === "render-action") to({ type: "rendered", id: e.data.id, headline: "Pay 500 psi to printer", detail: null });
});
window.show = (parent) => { window.PARENT = parent; frame.src = "${APP}/ask.html?account=tradeunion"; };
</script>`;

const browser = await chromium.launch({ executablePath: exe, headless: true });
const visitor = async ({ width, scheme }) => {
    const context = await browser.newContext({ viewport: width === "narrow" ? { width: 390, height: 844 } : { width: 1200, height: 900 }, deviceScaleFactor: 2, colorScheme: scheme });
    const problems = [];
    await context.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        const json = (value) => route.fulfill({ contentType: "application/json", body: JSON.stringify(value) });
        if (url.origin === HOME) return route.fulfill({ contentType: "text/html", body: HOME_PAGE });
        if (url.origin !== APP) return problems.push(`a request left the app: ${url.href}`), route.abort();
        if (url.pathname === "/graphql") {
            // (The node says as of which block it answers; while it is `behind`, that is the block before, with erin's votes of then.)
            const erin = union.members.find((x) => x.account === "erin");
            const now = erin.votes;
            const asked = route.request().headers()["psibase-at-least-block"] ?? "";
            behind.floors.push(asked);
            const late = behind.on && !(Number(asked) >= chain.block);
            if (late) erin.votes = behind.votes;
            const body = JSON.stringify(answer(route.request().postData() ?? ""));
            erin.votes = now;
            return route.fulfill({ contentType: "application/json", body, headers: { "Psibase-Block": String(late ? chain.block - 1 : chain.block) } });
        }
        if (url.pathname === "/__walk/who") return json({ user: model.user });
        if (url.pathname === "/__walk/plugin") return json(plugin(JSON.parse(route.request().postData())));
        if (url.pathname === "/common/common-lib.js") return route.fulfill({ contentType: "text/javascript", body: fs.readFileSync(path.join(here, "stub-common-lib.js")) });
        if (url.pathname === "/common/preferences.js") return route.fulfill({ contentType: "text/javascript", body: "" });
        const file = path.join(SITE, url.pathname === "/" ? "index.html" : url.pathname);
        if (!file.startsWith(SITE) || !fs.existsSync(file)) return problems.push(`not in the site: ${url.pathname}`), route.fulfill({ status: 404, body: "" });
        return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: fs.readFileSync(file), headers: { "Content-Security-Policy": fs.readFileSync(path.join(SITE, "_csp"), "utf8").trim().replaceAll("{{root}}", ROOT) } });
    });
    const page = await context.newPage();
    page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
    page.on("console", (m) => m.type() === "error" && problems.push(`console: ${m.text()}`));
    return { page, problems, close: () => context.close() };
};

let failed = 0;
const step = async (name, run) => {
    try {
        await run();
        console.log(`ok    ${name}`);
    } catch (e) {
        failed++;
        console.log(`FAIL  ${name}: ${String(e.message ?? e).split("\n")[0]}`);
    }
};
const is = (got, want, what) => {
    if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`${what}: ${JSON.stringify(got)}, not ${JSON.stringify(want)}`);
};
const go = async (v, as, query) => ((model.user = as), await v.page.goto(`${APP}/${query}`), await v.page.waitForSelector(".uv-body"));
const shot = (v, name, look) => v.page.screenshot({ path: path.join(SHOTS, `social-unionvote-${name}-${look}.png`), fullPage: true });
const text = (v) => v.page.locator("#page").innerText();
/** Words that are the plumbing's: shown only inside Details. */
const PLUMBING = /auth service|rawData|checkAuthSys|runAs|pssz|00ff|::/i;

for (const [width, scheme] of [["wide", "light"], ["narrow", "dark"]]) {
    const look = `${width}-${scheme}`;
    const v = await visitor({ width, scheme });
    motions.length = 0;
    sent.length = 0;
    Object.assign(model, { llcDeciding: true, sendFails: false, inRole: null });
    const old = open("erin", "Rent the hall for May", [["dave", true], ["erin", true]], 86400 * 5);
    (old.state = "executed"), (old.ended = NOW() - 86400 * 4);
    const pay = open("dave", "Strike leaflets for Saturday", [], 3600);

    await step(`${look}: the union page shows members, votes held, the rule and its motions`, async () => {
        await go(v, "dave", "?union=tradeunion");
        is(await v.page.locator(".uv-top h1").innerText(), "tradeunion", "the head");
        is(await v.page.locator(".uv-as").getAttribute("data-votes"), "20", "the votes dave is voting with");
        is(await v.page.locator(".uv-row").evaluateAll((rows) => rows.map((r) => [r.dataset.member, r.dataset.votes])), [["larimerllc", "12"], ["dave", "20"], ["erin", "16"], ["franksons", "6"], ["harborcoop", "6"]], "members and votes");
        const said = await text(v);
        if (!/5 members · 60 votes · a motion passes at 31 · voting stays open 3 days/.test(said)) throw new Error("the rule line is not there");
        is(await v.page.locator(".uv-item").evaluateAll((items) => items.map((i) => [i.dataset.motion, i.dataset.state])), [["12", "open"], ["11", "executed"]], "open then past motions");
        if (PLUMBING.test(said)) throw new Error(`plumbing words outside Details: ${PLUMBING.exec(said)[0]}`);
        await shot(v, "union", look);
    });

    await step(`${look}: a motion shows the tally by votes held, the countdown, and a member that is an account by its own service's answer`, async () => {
        await go(v, "dave", `?motion=${pay.id}`);
        is(await v.page.locator(".uv-tally").evaluate((t) => ({ ...t.dataset })), { yes: "0", no: "0", total: "60", needed: "31" }, "the tally");
        if (!/2 days 2[23] hours/.test(await v.page.locator(".uv-clock b").innerText())) throw new Error("the countdown is not 2 days 22 or 23 hours");
        is(await v.page.locator('.uv-row[data-member="larimerllc"]').getAttribute("data-seat"), "deciding", "the LLC's seat");
        const llc = await v.page.locator('.uv-row[data-member="larimerllc"] .uv-say').innerText();
        if (!/deciding — 1 more manager needed/.test(llc)) throw new Error(`the LLC's line: ${llc}`);
        is(await v.page.locator('.uv-row[data-member="larimerllc"] a.open').getAttribute("href"), `https://auth-multi.${ROOT}/?waiting=7`, "the way to the LLC's page");
        is(await v.page.locator('.uv-row[data-member="erin"] .uv-say').innerText(), "erin has not voted", "a member with no answer");
        is(await v.page.locator('.uv-says > div').first().evaluate((d) => d.firstChild.textContent), "Pay 500 psi to printer", "what it does, in its owner's words");
        if (PLUMBING.test(await text(v))) throw new Error("plumbing words outside Details");
        await v.page.locator(".uv-disc > button").click();
        if (!/auth service union-vote/.test(await v.page.locator(".uv-disc").innerText())) throw new Error("Details does not name the service");
        await v.page.locator(".uv-disc > button").click();
        await shot(v, "motion-open", look);
    });

    await step(`${look}: somebody who is not a member is shown no vote buttons`, async () => {
        await go(v, "mallory", `?motion=${pay.id}`);
        is(await v.page.locator("button[data-act^=vote]").count(), 0, "vote buttons");
        if (!/You are not a member of tradeunion/.test(await text(v))) throw new Error("it does not say why");
    });

    await step(`${look}: a member votes once; the page sends exactly that vote and shows it counted by votes held`, async () => {
        await go(v, "dave", `?motion=${pay.id}`);
        const before = sent.length;
        await v.page.locator("button[data-act=vote-yes]").click();
        await v.page.waitForSelector('.uv-row[data-member="dave"][data-vote="yes"]');
        is(sent.slice(before).filter((s) => !["describe", "seats"].includes(s.method)), [{ method: "vote", params: [pay.id, true], user: "dave" }], "what was sent");
        is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "20", "yes votes");
        is(await v.page.locator("button[data-act^=vote]").count(), 0, "vote buttons after voting");
        if (!/You voted yes with 20 votes/.test(await text(v))) throw new Error("it does not say the vote");
        // 20 of 60 is a third of the bar, not one member of five.
        const part = await v.page.locator(".uv-bar").evaluate((bar) => bar.querySelector("i.y").getBoundingClientRect().width / bar.getBoundingClientRect().width);
        if (Math.abs(part - 20 / 60) > 0.01) throw new Error(`the yes part of the bar is ${part.toFixed(3)} of it, not 0.333`);
    });

    await step(`${look}: the vote that passes it is said beforehand, and a passed motion offers its sending, charged to the union`, async () => {
        await go(v, "erin", `?motion=${pay.id}`);
        if (!/Your 16 votes would pass this motion/.test(await text(v))) throw new Error("erin is not told that her vote passes it");
        await v.page.locator("button[data-act=vote-yes]").click();
        await v.page.waitForSelector("button[data-act=execute]");
        is(await v.page.locator(".uv-body").getAttribute("data-passed"), "true", "passed");
        if (!/Sending is charged to tradeunion, not to you/.test(await text(v))) throw new Error("who pays is not said");
        await shot(v, "motion-passed", look);
    });

    await step(`${look}: a send the chain refuses is said as nothing sent, in the chain's words, and the motion stays`, async () => {
        model.sendFails = true;
        await v.page.locator("button[data-act=execute]").click();
        await v.page.waitForSelector("#said.bad");
        if (!/Nothing was sent\. tradeunion has no fuel left/.test(await v.page.locator("#said").innerText())) throw new Error("the refusal is not shown");
        is(await v.page.locator("#said").getAttribute("data-kind"), "bad", "the kind of an ordinary refusal");
        is(await v.page.locator(".uv-body").getAttribute("data-state"), "open", "the motion's state");
        // A refusal that only has the word in it is a refusal: the kind is the start of the message, nothing else.
        model.sendFails = "refused: tradeunion already proposed: Proposed for nobody";
        await v.page.locator("button[data-act=execute]").click();
        await v.page.waitForFunction(() => /already proposed/.test(document.getElementById("said")?.textContent ?? ""));
        is(await v.page.locator("#said").innerText(), "Nothing was sent. refused: tradeunion already proposed: Proposed for nobody", "a refusal with the word in it");
        is(await v.page.locator("#said").getAttribute("data-kind"), "bad", "its kind");
        model.sendFails = false;
    });

    await step(`${look}: sending carries it out: one unsigned send of the union's, and the page says carried out`, async () => {
        const before = sent.length;
        await v.page.locator("button[data-act=execute]").click();
        await v.page.waitForSelector('.uv-body[data-state="executed"]');
        is(sent.slice(before).filter((s) => !["describe", "seats"].includes(s.method)), [{ method: "execute", params: ["tradeunion", pay.id], user: "erin" }], "what was sent");
        is(await v.page.locator(".uv-clock b").innerText(), "Carried out", "the clock");
        is(await v.page.locator("button.uv-btn").count(), 0, "buttons on an ended motion");
        await shot(v, "motion-carried-out", look);
    });

    await step(`${look}: what waits for a member is listed, and not what they voted on or what ended`, async () => {
        const next = open("larimerllc", "Join the harbour federation", [["larimerllc", true]], 600);
        await go(v, "dave", "");
        is(await v.page.locator(".uv-body").getAttribute("data-waiting"), "1", "how many wait for dave");
        is(await v.page.locator(".uv-list").first().locator(".uv-item").evaluateAll((i) => i.map((x) => x.dataset.motion)), [String(next.id)], "which");
        await go(v, "larimerllc", "");
        is(await v.page.locator(".uv-body").getAttribute("data-waiting"), "0", "how many wait for the proposer who voted");
        await shot(v, "home", look);
    });

    await step(`${look}: a union page left open reads again when the client plugin says that union's members changed, with nothing pressed, and draws what the node has as of the event's block (its questions go by the library's fetch, which says the block); not for another account, and not under a name being typed`, async () => {
        const erin = union.members.find((x) => x.account === "erin");
        const votesShown = () => v.page.locator('.uv-row[data-member="erin"]').getAttribute("data-votes");
        try {
        await go(v, "erin", "?union=tradeunion");
        await v.page.evaluate(() => (window.__sinceLoad = 1));
        is(await votesShown(), "16", "erin's votes before");
        // The change is in a new block, and the node is still a block behind: it answers as of the block before
        // whatever does not ask for the event's block.
        Object.assign(behind, { on: true, votes: 16, floors: [] });
        erin.votes = 17;
        chain.block++;
        await v.page.evaluate((block) => window.__tell("roles_members_changed", { account: "tradeunion" }, block), chain.block);
        await v.page.waitForFunction(() => document.querySelector('.uv-row[data-member="erin"]')?.dataset.votes === "17", null, { timeout: 5000 }).catch(() => {
            throw new Error(`erin's row still says ${erin.votes === 17 ? "16" : "?"} votes: the page drew an answer from before the event's block (its questions asked for: ${behind.floors.map((x) => x || "nothing").join(", ") || "none were asked"})`);
        });
        is(behind.floors.every((x) => x === String(chain.block)), true, `every question after the event asked for its block (${behind.floors.join(", ")})`);
        behind.on = false;
        if (!/5 members · 61 votes · a motion passes at 31/.test(await text(v))) throw new Error("the rule line did not follow");
        erin.votes = 18;
        await v.page.evaluate(() => window.__tell("roles_members_changed", { account: "harborcoop" }));
        await v.page.waitForTimeout(500);
        is(await votesShown(), "17", "erin's votes after another account's change (the page was not read again)");
        is(await v.page.evaluate(() => window.__sinceLoad), 1, "the page was not loaded again");
        await go(v, "erin", "");
        await v.page.locator('input[name="union"]').fill("trade");
        await v.page.evaluate(() => (document.querySelector(".uv-body").dataset.kept = "1"));
        await v.page.evaluate(() => window.__tell("roles_members_changed", { account: "tradeunion" }));
        await v.page.waitForTimeout(500);
        is(await v.page.locator('input[name="union"]').inputValue(), "trade", "what was being typed");
        is(await v.page.locator(".uv-body").getAttribute("data-kept"), "1", "the start page under typing was left alone");
        await v.page.locator('input[name="union"]').fill("");
        await v.page.evaluate(() => window.__tell("roles_members_changed", { account: "tradeunion" }));
        await v.page.waitForFunction(() => document.querySelector(".uv-body") && !document.querySelector(".uv-body").dataset.kept, null, { timeout: 5000 });
        } finally {
            // (The model is put back whatever happened: the steps after this one read it.)
            erin.votes = 16;
            behind.on = false;
        }
    });

    await step(`${look}: in a role a send that became a proposal is said calmly as waiting, never as done or as refused, and nothing on the page moves`, async () => {
        const NOTICE = "Proposed for larimerllc — waiting for approval";
        const calm = async (what) => {
            await v.page.waitForSelector('#said[data-kind="proposed"]');
            is(await v.page.locator("#said").innerText(), NOTICE, `the notice after ${what}`);
            is(await v.page.locator("#said.bad").count(), 0, `a refusal's look after ${what}`);
            const all = await text(v);
            if (/Nothing was sent|proposed:/.test(all)) throw new Error(`after ${what} the page frames it as a failure: ${/Nothing was sent|proposed:/.exec(all)[0]}`);
            if (/You voted|Filed as closed|Withdrawn|Carried out|Sent\./.test(all)) throw new Error(`after ${what} the page says it is done: ${/You voted|Filed as closed|Withdrawn|Carried out|Sent\./.exec(all)[0]}`);
        };
        model.inRole = "larimerllc";
        // A vote: the tally and the member's row are as they were, and the vote can still be cast.
        const roled = open("larimerllc", "Buy a banner", [], 900);
        await go(v, "larimerllc", `?motion=${roled.id}`);
        await v.page.locator("button[data-act=vote-yes]").click();
        await calm("a vote");
        is(await v.page.locator(".uv-tally").evaluate((t) => [t.dataset.yes, t.dataset.no]), ["0", "0"], "the tally after a vote that is only proposed");
        is(await v.page.locator('.uv-row[data-member="larimerllc"]').getAttribute("data-vote"), "", "the member's own row");
        is(await v.page.locator("button[data-act^=vote]").count(), 2, "vote buttons still offered");
        // Withdrawing its own motion: the motion stays open.
        await v.page.locator("button[data-act=withdraw]").click();
        await calm("withdrawing");
        is(await v.page.locator(".uv-body").getAttribute("data-state"), "open", "the motion after a withdrawal that is only proposed");
        // Sending a passed motion: it stays passed and unsent.
        roled.votes.push({ member: "dave", yes: true, when: NOW() }, { member: "erin", yes: true, when: NOW() });
        await go(v, "larimerllc", `?motion=${roled.id}`);
        await v.page.locator("button[data-act=execute]").click();
        await calm("sending it now");
        is(await v.page.locator(".uv-body").getAttribute("data-state"), "open", "the motion after a send that is only proposed");
        is(await v.page.locator("button[data-act=execute]").count(), 1, "the send still offered");
        await shot(v, "proposed-in-role", look);
        // Filing an ended motion as closed.
        roled.closes = NOW() - 5;
        await go(v, "larimerllc", `?motion=${roled.id}`);
        await v.page.locator("button[data-act=close]").click();
        await calm("filing it as closed");
        is(await v.page.locator("button[data-act=close]").count(), 1, "the filing still offered after a closing that is only proposed");
        if (roled.state !== "open") throw new Error("the walk's own model filed it");
        model.inRole = null;
    });

    await step(`${look}: the ask page shows the whole transaction in its owner's words, the period and the member's votes, and hands back what was typed`, async () => {
        await v.page.goto(`${HOME}/`);
        await v.page.evaluate(() => window.show("larimerllc"));
        const ask = v.page.frameLocator("#ask");
        await ask.locator("form.uv-body").waitFor();
        is(await ask.locator(".uv-askhead b").innerText(), "New motion for tradeunion", "the head");
        is(await ask.locator(".uv-says > div").first().evaluate((d) => d.firstChild.textContent), "Pay 500 psi to printer", "the whole transaction");
        const said = await ask.locator("#page").innerText();
        if (!/3 days, set by tradeunion/.test(said)) throw new Error("the voting period is not shown");
        if (!/larimerllc holds 12 of 60 votes; a motion passes at 31/.test(said)) throw new Error("the member's votes and the pass mark are not said");
        if (PLUMBING.test(said)) throw new Error("plumbing words on the ask page");
        await ask.locator("#title").fill("Strike leaflets for Saturday");
        await shot(v, "ask", look);
        await ask.locator("button[data-act=continue]").click();
        await v.page.waitForFunction(() => window.heard.some((m) => m.type === "wrap-said"));
        const heard = await v.page.evaluate(() => window.heard);
        is(heard.map((m) => m.type), ["wrap-ready", "render-action", "wrap-said"], "what the page told Home, in order");
        const back = JSON.parse(Buffer.from(heard.at(-1).said, "hex").toString());
        is(back, { title: "Strike leaflets for Saturday", voteYes: true }, "what it handed back");
    });

    await step(`${look}: nothing the pages asked for was outside the site, and no script failed`, async () => is(v.problems, [], "problems"));
    await v.close();
}
await browser.close();
console.log(failed ? `${failed} FAILED` : "all steps passed");
console.log(`pictures: ${SHOTS}`);
process.exit(failed ? 1 : 0);
