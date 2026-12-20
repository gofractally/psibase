// THE PAGES' WALK, ON DUMMY HOOKS. Union Vote's site (../site) in a headless browser, with the network played by
// this script: nothing is listened on and nothing leaves the machine (every request of the page is answered here,
// by `route`). What the app's client plugin would answer comes from a small model below that keeps the service's
// own rule (yes votes x 2 > all votes). It checks what the pages DRAW and SEND; the service, the query service and
// the plugin are checked by their own tests, and a live node by a later walk.
//
// WHAT THE PAGES READ IS PLAYED AS THE CLIENT PLUGIN ANSWERS IT, AND AS IT HOLDS IT. The pages read only the live
// queries of `/live.js` (`watch`, `check`); the walk serves stub-live.js in its place, which holds what it read
// as the plugin does and asks this script for the rest (`/__walk/live`, answered by `live` below in the fields of
// ../queries/*.graphql). So:
//   - a change of a union's members reaches a page of one of the reader's own unions with nothing pressed (the
//     walk says it as the chain would: `window.__membersChanged(account)`, and `/__walk/told` says who is told);
//   - a motion that was opened, voted on or ended reaches the pages of the union's members, and of the union,
//     with nothing pressed (`window.__motionSaid(account)`); to anybody else another member's vote shows only
//     after the page said `check` (when it is opened, and after a send);
//   - a motion's id is sent as a 64-bit number (a BigInt), never as a JavaScript number;
//   - what is held outlives a page load, as the plugin does: a navigation is first drawn from what was held, and
//     the page's `check` at its opening makes it current. `go` therefore waits until the page is SETTLED (nothing
//     asked of the walk is under way, and nothing says "Reading…") before a step looks at it. `restart` starts
//     the plugin again: it then holds nothing, for anybody. A step that changes the model behind the plugin's
//     back in a way the chain could not (another account in a member's place, another wording) says `restart`;
//   - a page that asks the query service itself (`/graphql`, `/pql`) is a problem, and is refused.
//   - a page has no clock: a motion is open or closed as the answer says, whatever this device's time is, and a
//     page starts no timer (every `setInterval` and `setTimeout` is written down before a page's scripts run).
//
// AN ACCOUNT IS A NUMBER (gofractally/psibase#2718). The record names every account by the text of its number;
// somebody signs in with a NAME. For most the two are one text; for an account whose name does not fit the number
// the record's text is `#` and 13 characters. The model keeps the record's texts and knows which name says which
// (`WRITTEN`, checked against the tree's own names coder before anything is walked), as the query service and the
// client plugin know it by number.
//
// WHICH TEXT A PAGE IS HANDED (seen on a node, 20 Dec 2026). What the CLIENT PLUGIN answers comes through the
// network's host, which words every account of the plugin's reads by its NAME where the service has the packed door
// (it has), and hands on the service's own text, the number's, where a question goes by the text door. The plugin
// says both of every account: `account` (worded so: for showing) and `number` (the text of the number: what two
// mentions of one account are matched by). The walk answers in names or (`model.words`) in the record's texts. A
// page is to hold under both: the steps about an account whose name does not fit its number are walked once for
// each. (`model.words` "mixed", one step: a union's members in names and a motion's accounts in the record's
// texts, so that a page that matches the two by `account` is seen.)
//
//   cd <a directory with node_modules/playwright-core> && node <this file> [site-dir]
//   SHOTS=<dir> for the pictures; CHROME=<path> for another browser (without it: the one in the macOS cache of
//   Playwright where that is there, else Playwright's own); CODEC=<path> for the names coder
//   (packages/shared-ui/lib/account-codec.ts), where this file is not run from its place in the tree.
import fs from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { chromium } from "playwright-core";

const here = path.dirname(fileURLToPath(import.meta.url));
const SITE = path.resolve(process.argv[2] ?? path.join(here, "../site"));
const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "union-vote-walk");
fs.mkdirSync(SHOTS, { recursive: true });
const ROOT = "uvwalk.localhost";
const APP = `https://union-vote.${ROOT}`;
const HOME = `https://home.${ROOT}`;
const MAC = path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
/** The browser: the one named; else the macOS one where it is there; else none named (Playwright's own, as on Linux). */
const exe = process.env.CHROME ?? (fs.existsSync(MAC) ? MAC : undefined);
/** The names coder: the tree's own, which the network's library exports to a page (node runs it as it is; a page is served it with its types taken out). */
const CODEC = path.resolve(process.env.CODEC ?? path.join(here, "../../../shared-ui/lib/account-codec.ts"));
const { accountName, accountNumber } = await import(pathToFileURL(CODEC).href);

// ---------------------------------------------------------------- the model

const NOW = () => Math.floor(Date.now() / 1000);
const iso = (s) => new Date(s * 1000).toISOString().replace(".000Z", "Z");
/** The names that do not fit their numbers, and the text the record names each account by. */
const WRITTEN = { tkbznonku: "#lahl5g6q6hxia", mhcfhrdpw: "#ofv5wkvollsqa" };
/** An account as the record writes it, whichever of its texts says it. */
const written = (text) => WRITTEN[text] ?? text;
/** An account by its name, whichever of its texts says it. */
const NAMED = Object.fromEntries(Object.entries(WRITTEN).map(([name, text]) => [text, name]));
const named = (text) => NAMED[text] ?? text;
/** An account as the network's host words it in what the client plugin reads: by its name, or by the record's text (`model.words`; "mixed": a union's members by name, a motion's accounts, `inMotion`, by the record's text). */
const worded = (text, inMotion = false) => (model.words === "names" || (model.words === "mixed" && !inMotion) ? named(text) : written(text));
/** Whether two texts say one account. */
const same = (a, b) => !!a && !!b && written(a) === written(b);
// (The walk's names are what it takes them for, by the coder: every other name it uses reads back as itself.)
for (const name of ["tradeunion", "larimerllc", "dave", "erin", "franksons", "harborcoop", "mallory", ...Object.keys(WRITTEN)]) {
    const text = accountName(accountNumber(name));
    if (text !== written(name)) throw new Error(`the walk takes ${name} to be written ${written(name)}; the names coder says ${JSON.stringify(text)}`);
}
const union = { account: "tradeunion", period: 3 * 86400, changes: 1, changed: NOW() - 86400 * 30, members: [["larimerllc", 12], ["dave", 20], ["erin", 16], ["franksons", 6], ["harborcoop", 6]].map(([account, votes]) => ({ account, votes })) };
const motions = [];
const sent = []; // what the pages sent through the plugin
/** A motion's id as a page is to send it: a 64-bit number, which reaches the walk as its digits and `n`. */
const u64 = (id) => `${id}n`;
const asks = []; // what the plugin (stub-live.js) read: { name, variables, user, why } ("first", "check" or "told")
const open = (proposer, title, votes = [], age = 3600) => (motions.push({ id: motions.length + 11, account: union.account, proposer, title, actions: [{ sender: union.account, service: "tokens", method: "credit", rawData: [0, 255] }], votes: votes.map(([member, yes]) => ({ member, yes, when: NOW() - 60 })), opened: NOW() - age, closes: NOW() - age + union.period, state: "open", ended: 0 }), motions.at(-1));
/**
 * A motion as it stands, by the service's rule: what is the same for every reader. `saidOpen` on a motion: the
 * answer still says it open (`closed` false) though its closing time is past, as an answer from before that time does.
 */
const view = (m) => {
    const total = union.members.reduce((n, x) => n + x.votes, 0);
    const held = (yes) => union.members.filter((x) => m.votes.some((v) => v.member === x.account && v.yes === yes)).reduce((n, x) => n + x.votes, 0);
    const [yes, no] = [held(true), held(false)];
    const over = m.state === "open" && NOW() >= m.closes && !m.saidOpen;
    return { id: String(m.id), title: m.title, opened: iso(m.opened), closes: iso(m.closes), ended: m.state === "open" ? "" : iso(m.ended), state: over ? "expired" : m.state, yes, no, total, needed: Math.floor(total / 2) + 1, passed: m.state === "executed" || yes * 2 > total, cannotPass: (total - no) * 2 <= total, executed: m.state === "executed", closed: m.state !== "open" || over, secondsLeft: m.state === "open" ? Math.max(0, m.closes - NOW()) : 0 };
};
const isMember = (user) => union.members.some((x) => same(x.account, user));
/** Whether the chain tells `user` of the union's changes: its members, and the union itself. */
const ownUnion = (user) => !!user && (isMember(user) || same(user, union.account));
/** The fields `fields` (their names, spaced) of `o`: an answer holds what its query selects, and nothing else. */
const only = (o, fields) => Object.fromEntries(fields.split(" ").map((k) => [k, o[k]]));
/**
 * THE APP'S CLIENT PLUGIN'S WORDS, as `user` reads them (nobody: null). Which member the reader is (`you`), the
 * votes it holds (`yours`), what it voted (`voted`) and whether it moved a motion (`youMoved`) are said BY NUMBER.
 * Every account is worded as the host words it (`worded`), with the text of its number beside it (`number`,
 * `unionNumber`). A union is found by either of its texts. (`packages/user/UnionVote/client-plugin`, whose own
 * tests check it.)
 */
const unionAs = (account, user) => {
    if (typeof account !== "string" || !same(account, union.account)) return null;
    const total = union.members.reduce((n, x) => n + x.votes, 0);
    const members = union.members.map((x) => ({ account: worded(x.account), number: written(x.account), votes: x.votes, you: same(x.account, user) }));
    return { account: worded(union.account), number: written(union.account), totalVotes: total, needed: Math.floor(total / 2) + 1, period: union.period, governed: true, changes: union.changes, changed: iso(union.changed), yours: members.find((x) => x.you)?.votes ?? 0, members };
};
const motionAs = (m, user) => ({
    ...view(m),
    union: worded(m.account, true),
    unionNumber: written(m.account),
    proposer: worded(m.proposer, true),
    voted: ((vote) => (vote ? (vote.yes ? "yes" : "no") : ""))(m.votes.find((v) => same(v.member, user))),
    youMoved: same(m.proposer, user),
    votes: m.votes.map((v) => ({ member: worded(v.member, true), number: written(v.member), yes: v.yes, votes: union.members.find((x) => same(x.account, v.member))?.votes ?? 0, when: iso(v.when) })),
    notVoted: union.members.filter((x) => !m.votes.some((v) => same(v.member, x.account))).map((x) => ({ account: worded(x.account, true), number: written(x.account), votes: x.votes, you: same(x.account, user) })),
    actions: m.actions.map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: a.rawData })),
});
/** A motion in a list (../queries/home.graphql, union.graphql). */
const LISTED = "id title proposer state passed executed closed yes total needed closes ended secondsLeft";
/**
 * ONE ANSWER OF A LIVE QUERY (../queries/<name>.graphql), as a page is handed it (`itemOf` of the site's read.js):
 * `{ data, followed }` or `{ error, followed: false }`. `followed` is true for an answer whose union the reader is a
 * member of (or is), and for the start page's (it holds only the reader's own unions); false for anybody else's:
 * and whose union is one the reader is a member of (or is): so never for `home`, `union`, `motion`.
 */
const live = ({ name, variables, user }) => {
    if (model.liveFails) return { error: model.liveFails, followed: false };
    const unionOf = (fields, memberFields) => ((u) => u && { ...only(u, fields), members: u.members.map((x) => only(x, memberFields)) })(unionAs(variables?.account, user));
    const listed = (list) => list.map((m) => only(motionAs(m, user), LISTED)).reverse();
    switch (name) {
        case "home":
            if (!user) return { error: "Sign in first.", followed: false };
            return { data: { unions: isMember(user) ? [{ ...only(unionAs(union.account, user), "account number yours totalVotes needed"), members: union.members.map((x) => ({ account: worded(x.account) })) }] : [], awaiting: isMember(user) ? listed(motions.filter((m) => m.state === "open" && NOW() < m.closes && !m.votes.some((v) => same(v.member, user)))) : [] }, followed: true };
        case "union": {
            const u = unionOf("account number totalVotes needed period governed changes changed yours", "account number votes you");
            return { data: { union: u, motions: u ? listed(motions) : [] }, followed: !!u && ownUnion(user) };
        }
        case "motion": {
            const m = motions.find((x) => String(x.id) === String(variables?.id));
            return { data: { motion: m ? motionAs(m, user) : null }, followed: !!m && ownUnion(user) };
        }
        case "members": {
            const u = unionOf("account number yours", "account number votes you");
            return { data: { union: u }, followed: !!u && ownUnion(user) };
        }
        case "asked": {
            const u = unionOf("period totalVotes needed", "number votes");
            return { data: { union: u }, followed: !!u && ownUnion(user) };
        }
        default:
            return { error: `no such query: ${name}`, followed: false };
    }
};
/** Whether the chain tells the plugin of `user` that the members of `account` changed: only of the reader's own unions. */
const told = ({ account, user }) => typeof account === "string" && same(account, union.account) && ownUnion(user);
/** The plugin's `api`, as the pages call it. */
const plugin = ({ method, params, user }) => {
    sent.push({ method, params, user });
    // (A motion is named by a 64-bit number, which reaches the walk as its digits and `n`: see stub-common-lib.js.)
    const named = params[method === "execute" ? 1 : 0];
    const m = typeof named === "string" ? motions.find((x) => u64(x.id) === named) : undefined;
    if (!m && ["vote", "execute", "close"].includes(method)) return { error: `no such motion: ${JSON.stringify(named)}` };
    // In a role the host turns every send into a proposal and answers it as NOT sent, kind `proposed`: nothing changes.
    if (model.inRole && SENDS.includes(method)) return { error: `proposed: Proposed for ${model.inRole} — waiting for approval` };
    switch (method) {
        case "describe":
            if (!m) return { error: "no such motion" };
            return { value: m.actions.map((a) => ({ service: a.service, method: a.method, headline: "Pay 500 psi to printer", detail: null })) };
        case "seats":
            // (A member is said as it was asked about: by the record's text of it.)
            return { value: params[1].map((member) => ((member === "larimerllc" && model.llcDeciding) || (!!model.alsoDeciding && member === model.alsoDeciding) ? { member, state: "deciding", headline: "1 more manager needed", service: "auth-multi", link: "/?waiting=7" } : { member, state: "none", headline: null, service: null, link: null })) };
        case "vote":
            if (!union.members.some((x) => same(x.account, user))) return { error: "not authorized: only a member of the union" };
            if (m.votes.some((v) => same(v.member, user))) return { error: "already voted" };
            m.votes.push({ member: written(user), yes: params[1], when: NOW() });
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
/** `run`: which start of the plugin this is (stub-live.js drops what it held under another). `liveFails`: the words every read fails with, while set. */
const model = { user: null, llcDeciding: false, alsoDeciding: null, sendFails: false, inRole: null, words: "names", run: 1, liveFails: null };
/** The plugin is started again: it holds nothing, for anybody. The next page reads everything it shows. */
const restart = () => void model.run++;
/** What the plugin is to wait with: `send` (the answer to a vote, a sending, a closing), `check` (what it reads again for `check`). */
const gate = { send: null, check: null };
/** Holds back the answers of `what` until the function it returns is called. */
const hold = (what) => {
    let release;
    gate[what] = new Promise((resolve) => (release = resolve));
    return () => ((gate[what] = null), release());
};
const SENDS = ["vote", "execute", "close"];
/** What the pages sent since `before`, without what they only asked other apps (`describe`, `seats`). */
const sends = (before) => sent.slice(before).filter((s) => !["describe", "seats"].includes(s.method));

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

const browser = await chromium.launch(exe ? { executablePath: exe, headless: true } : { headless: true });
const visitor = async ({ width, scheme }) => {
    const context = await browser.newContext({ viewport: width === "narrow" ? { width: 390, height: 844 } : { width: 1200, height: 900 }, deviceScaleFactor: 2, colorScheme: scheme });
    const problems = [];
    // (Everything is answered here, at once: what has not come after a few seconds is not coming.)
    context.setDefaultTimeout(8000);
    await context.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        const json = (value) => route.fulfill({ contentType: "application/json", body: JSON.stringify(value) });
        if (url.origin === HOME) return route.fulfill({ contentType: "text/html", body: HOME_PAGE });
        if (url.origin !== APP) return problems.push(`a request left the app: ${url.href}`), route.abort();
        // (The pages read only the client plugin's live queries: a question to the query service is a page's fault.)
        if (/^\/(graphql|pql)$/.test(url.pathname)) return problems.push(`the page asked the query service: ${route.request().method()} ${url.pathname} ${(route.request().postData() ?? "").slice(0, 200)}`), route.abort();
        if (url.pathname === "/__walk/live") {
            const ask = JSON.parse(route.request().postData());
            asks.push(ask);
            if (gate.check && ask.why === "check") await gate.check;
            return json(live(ask));
        }
        if (url.pathname === "/__walk/told") return json({ told: told(JSON.parse(route.request().postData())) });
        if (url.pathname === "/__walk/who") return json({ user: model.user, run: model.run });
        if (url.pathname === "/__walk/plugin") {
            const call = JSON.parse(route.request().postData());
            if (gate.send && SENDS.includes(call.method)) await gate.send;
            return json(plugin(call));
        }
        // (The live queries are played: stub-live.js in the place of the site's own `/live.js`.)
        if (url.pathname === "/live.js") return route.fulfill({ contentType: "text/javascript", body: fs.readFileSync(path.join(here, "stub-live.js")) });
        if (url.pathname === "/common/common-lib.js") return route.fulfill({ contentType: "text/javascript", body: fs.readFileSync(path.join(here, "stub-common-lib.js")) });
        // (The names coder and the files beside it that it imports: the tree's own, the types taken out.)
        if (/^\/common\/account-[a-z]+\.ts$/.test(url.pathname) && fs.existsSync(path.join(path.dirname(CODEC), path.basename(url.pathname)))) return route.fulfill({ contentType: "text/javascript", body: stripTypeScriptTypes(fs.readFileSync(path.join(path.dirname(CODEC), path.basename(url.pathname)), "utf8")) });
        if (url.pathname === "/common/preferences.js") return route.fulfill({ contentType: "text/javascript", body: "" });
        const file = path.join(SITE, url.pathname === "/" ? "index.html" : url.pathname);
        if (!file.startsWith(SITE) || !fs.existsSync(file)) return problems.push(`not in the site: ${url.pathname}`), route.fulfill({ status: 404, body: "" });
        return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: fs.readFileSync(file), headers: { "Content-Security-Policy": fs.readFileSync(path.join(SITE, "_csp"), "utf8").trim().replaceAll("{{root}}", ROOT) } });
    });
    // (Before any script of a page: every timer a page starts is written down, with where it was started from.)
    await context.addInitScript(() => {
        const timers = (window.__timers = []);
        for (const kind of ["setInterval", "setTimeout"]) {
            const own = window[kind];
            window[kind] = function (...args) {
                timers.push({ kind, from: String(new Error("started").stack) });
                return own.apply(this, args);
            };
        }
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
/**
 * SETTLED: the page is drawn from answers and nothing it asked of the walk is under way (the stubs count it), so
 * what a step reads next is what the page ends with. (Before the page's script ran, and while a page waits for an
 * answer, something says "Reading…" or "Starting…": `.uv-wait`.)
 */
const settled = (v) => v.page.waitForFunction(() => !!window.__walk && window.__walk.busy === 0 && !!document.querySelector(".uv-body") && !document.querySelector(".uv-wait"));
/**
 * Opens a page of the app as `as` (null: nobody is signed in) and waits until it is settled. The plugin still
 * holds what it read for `as` before (say `restart()` first for a plugin that holds nothing): the page is first
 * drawn from that, and is current once its own `check` at opening was answered, which is when this returns.
 */
const go = async (v, as, query) => ((model.user = as), await v.page.goto(`${APP}/${query}`), await settled(v));
/** A press that waits for nothing: the element's own `click()`, then the mouse on its middle. (A disabled button hears neither.) */
const press = async (v, selector) => {
    const button = v.page.locator(selector);
    await button.evaluate((b) => (b.scrollIntoView({ block: "center" }), b.click()));
    const box = await button.boundingBox();
    await v.page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
};
/** The head's quiet mark, where it is: [[data-live, its text]]. */
const notLive = (v) => v.page.locator(".uv-top .uv-notlive").evaluateAll((marks) => marks.map((m) => [m.dataset.live, m.textContent]));
const checks = (v) => v.page.evaluate(() => window.__walk.checks);
/** A time as this browser says it in the pages' form (its own place and language): what a page is to show for `t`, worked out apart from the site's code. */
const whenIn = (v, t) => v.page.evaluate((at) => new Date(at).toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }), iso(t));
/** The timers the site's own scripts started on the page shown (not the walk's, not the browser's driver's): [kind, the line it was started from]. */
const timers = (v) => v.page.evaluate(() => window.__timers.map((t) => [t.kind, t.from.split("\n").find((line) => /\/(main|lib|read|ask)\.js/.test(line))?.trim()]).filter(([, line]) => line));
const shot = (v, name, look) => v.page.screenshot({ path: path.join(SHOTS, `social-unionvote-${name}-${look}.png`), fullPage: true });
const text = (v) => v.page.locator("#page").innerText();
/** Words that are the plumbing's: shown only inside Details. */
const PLUMBING = /auth service|rawData|checkAuthSys|runAs|pssz|00ff|::/i;

for (const [width, scheme] of [["wide", "light"], ["narrow", "dark"]]) {
    const look = `${width}-${scheme}`;
    const v = await visitor({ width, scheme });
    motions.length = 0;
    sent.length = 0;
    Object.assign(model, { llcDeciding: true, alsoDeciding: null, sendFails: false, inRole: null, words: "names" });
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
        is(await v.page.locator('.uv-item[data-motion="12"] small').evaluate((line) => line.textContent), `Motion 12 · moved by dave · 0 of 60 votes yes, 31 pass it · closes ${await whenIn(v, pay.closes)}`, "the open motion's line, with when it closes");
        if (PLUMBING.test(said)) throw new Error(`plumbing words outside Details: ${PLUMBING.exec(said)[0]}`);
        await shot(v, "union", look);
    });

    await step(`${look}: a motion shows the tally by votes held, that it is open and when it closes, and a member that is an account by its own service's answer`, async () => {
        await go(v, "dave", `?motion=${pay.id}`);
        is(await v.page.locator(".uv-tally").evaluate((t) => ({ ...t.dataset })), { yes: "0", no: "0", total: "60", needed: "31" }, "the tally");
        is(await v.page.locator(".uv-clock").evaluate((box) => [box.dataset.state, ...[...box.children].map((part) => part.textContent)]), ["open", "Open", "voting closes", await whenIn(v, pay.closes)], "the motion's box: open, and when voting closes");
        is(await v.page.locator('.uv-row[data-member="larimerllc"]').getAttribute("data-seat"), "deciding", "the LLC's seat");
        const llc = await v.page.locator('.uv-row[data-member="larimerllc"] .uv-say').innerText();
        if (!/deciding — 1 more manager needed/.test(llc)) throw new Error(`the LLC's line: ${llc}`);
        is(await v.page.locator('.uv-row[data-member="larimerllc"] a.open').getAttribute("href"), `https://auth-multi.${ROOT}/?waiting=7`, "the way to the LLC's page");
        is(await v.page.locator('.uv-row[data-member="erin"] .uv-say').innerText(), "erin has not voted", "a member with no answer");
        is(await v.page.locator('.uv-says > div').first().evaluate((d) => d.firstChild.textContent), "Pay 500 psi to printer", "what it does, in its owner's words");
        if (PLUMBING.test(await text(v))) throw new Error("plumbing words outside Details");
        await v.page.locator(".uv-disc > button").click();
        const details = await v.page.locator(".uv-disc").innerText();
        if (!/auth service union-vote/.test(details)) throw new Error("Details does not name the service");
        // (The packed arguments are bytes in the plugin's answer, and are said in hex only here.)
        if (!/tradeunion → tokens::credit 00ff/.test(details)) throw new Error(`Details does not say the action with its packed arguments: ${details}`);
        await v.page.locator(".uv-disc > button").click();
        await shot(v, "motion-open", look);
    });

    await step(`${look}: somebody who is not a member is shown no vote buttons`, async () => {
        await go(v, "mallory", `?motion=${pay.id}`);
        is(await v.page.locator("button[data-act^=vote]").count(), 0, "vote buttons");
        if (!/You are not a member of tradeunion/.test(await text(v))) throw new Error("it does not say why");
    });

    await step(`${look}: a member votes once; the page sends exactly that vote and shows it counted by votes held, and what it said of it stays`, async () => {
        await go(v, "dave", `?motion=${pay.id}`);
        const before = sent.length;
        await v.page.locator("button[data-act=vote-yes]").click();
        await v.page.waitForSelector('.uv-row[data-member="dave"][data-vote="yes"]');
        await settled(v);
        is(sends(before), [{ method: "vote", params: [u64(pay.id), true], user: "dave" }], "what was sent");
        is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "20", "yes votes");
        is(await v.page.locator("button[data-act^=vote]").count(), 0, "vote buttons after voting");
        if (!/You voted yes with 20 votes/.test(await text(v))) throw new Error("it does not say the vote");
        // (What was said of the send stays on the page that was drawn again from the plugin's new answer.)
        is(await v.page.locator("#said").evaluateAll((said) => said.map((p) => [p.dataset.kind, p.textContent])), [["done", "You voted yes."]], "what the page says of the send, after the plugin read again");
        // 20 of 60 is a third of the bar, not one member of five.
        const part = await v.page.locator(".uv-bar").evaluate((bar) => bar.querySelector("i.y").getBoundingClientRect().width / bar.getBoundingClientRect().width);
        if (Math.abs(part - 20 / 60) > 0.01) throw new Error(`the yes part of the bar is ${part.toFixed(3)} of it, not 0.333`);
    });

    await step(`${look}: the vote that passes it is said beforehand, and a passed motion offers its sending, charged to the union`, async () => {
        await go(v, "erin", `?motion=${pay.id}`);
        if (!/Your 16 votes would pass this motion/.test(await text(v))) throw new Error("erin is not told that her vote passes it");
        await v.page.locator("button[data-act=vote-yes]").click();
        await v.page.waitForSelector("button[data-act=execute]");
        await settled(v);
        is(await v.page.locator(".uv-body").getAttribute("data-passed"), "true", "passed");
        if (!/Sending is charged to tradeunion, not to you/.test(await text(v))) throw new Error("who pays is not said");
        await shot(v, "motion-passed", look);
    });

    await step(`${look}: a send the chain refuses is said as nothing sent, in the chain's words, and the motion stays`, async () => {
        model.sendFails = true;
        try {
            await v.page.locator("button[data-act=execute]").click();
            await v.page.waitForSelector("#said.bad");
            await settled(v);
            if (!/Nothing was sent\. tradeunion has no fuel left/.test(await v.page.locator("#said").innerText())) throw new Error("the refusal is not shown");
            is(await v.page.locator("#said").getAttribute("data-kind"), "bad", "the kind of an ordinary refusal");
            is(await v.page.locator(".uv-body").getAttribute("data-state"), "open", "the motion's state");
            // A refusal that only has the word in it is a refusal: the kind is the start of the message, nothing else.
            model.sendFails = "refused: tradeunion already proposed: Proposed for nobody";
            await v.page.locator("button[data-act=execute]").click();
            await v.page.waitForFunction(() => /already proposed/.test(document.getElementById("said")?.textContent ?? ""));
            await settled(v);
            is(await v.page.locator("#said").innerText(), "Nothing was sent. refused: tradeunion already proposed: Proposed for nobody", "a refusal with the word in it");
            is(await v.page.locator("#said").getAttribute("data-kind"), "bad", "its kind");
        } finally {
            model.sendFails = false;
        }
    });

    await step(`${look}: sending carries it out: one unsigned send of the union's, and the page says carried out`, async () => {
        const before = sent.length;
        await v.page.locator("button[data-act=execute]").click();
        await v.page.waitForSelector('.uv-body[data-state="executed"]');
        await settled(v);
        is(sends(before), [{ method: "execute", params: ["tradeunion", u64(pay.id)], user: "erin" }], "what was sent");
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

    // FAULT: main.js `clock` (or `yourPart`) takes a motion for closed by this device's clock (`closes` against `Date.now()`, as the page did before) instead of by the answer's `closed`.
    await step(`${look}: a motion whose closing time is past says "Open" as long as the answer says it open, and "Closed" only from an answer that says so`, async () => {
        const due = open("larimerllc", "Fix the gate", [], 600);
        try {
            // (The answer is from before the closing time: it says the motion open, with a closing time that is past by now.)
            Object.assign(due, { closes: NOW() - 3600, saidOpen: true });
            await go(v, "dave", `?motion=${due.id}`);
            is(await v.page.locator(".uv-clock").evaluate((box) => [box.dataset.state, ...[...box.children].map((part) => part.textContent)]), ["open", "Open", "voting closes", await whenIn(v, due.closes)], "the motion's box, from an answer that says it open");
            is(await v.page.locator("button.uv-btn").evaluateAll((all) => all.map((b) => b.dataset.act)), ["vote-no", "vote-yes"], "what is offered, from an answer that says it open");
            await go(v, "dave", "?union=tradeunion");
            is(await v.page.locator(`.uv-item[data-motion="${due.id}"]`).evaluate((item) => [item.dataset.state, item.querySelector(".uv-chip").textContent, item.parentElement === document.querySelector(".uv-list")]), ["open", "Voting open", true], "its line on the union's page: open, among the open motions");
            // The chain says it closed now. Nothing tells the plugin of a motion: the page says so once it was opened again.
            await go(v, "dave", `?motion=${due.id}`);
            due.saidOpen = false;
            await v.page.evaluate(() => window.__membersChanged("harborcoop"));
            await settled(v);
            is(await v.page.locator(".uv-clock b").innerText(), "Open", "the motion's box before the plugin has read again");
            await go(v, "dave", `?motion=${due.id}`);
            is(await v.page.locator(".uv-clock").evaluate((box) => [box.dataset.state, ...[...box.children].map((part) => part.textContent)]), ["expired", "Closed", "did not pass", await whenIn(v, due.closes)], "the motion's box, from an answer that says it closed");
            is(await v.page.locator("button.uv-btn").evaluateAll((all) => all.map((b) => b.dataset.act)), ["close"], "what is offered, from an answer that says it closed");
        } finally {
            motions.splice(motions.indexOf(due), 1);
        }
    });

    // FAULT: main.js (or lib.js) starts a timer: the countdown's `setInterval` of before, or anything that draws or reads again because time passed.
    await step(`${look}: no page starts a timer: not the start page, a union's page, an open motion's page, nor a vote sent from it`, async () => {
        const timed = open("larimerllc", "Oil the hinges", [], 600);
        try {
            for (const [query, what] of [["", "the start page"], ["?union=tradeunion", "a union's page"], [`?motion=${timed.id}`, "an open motion's page"]]) {
                await go(v, "harborcoop", query);
                is(await timers(v), [], `the timers the site's scripts started on ${what}`);
            }
            // (The walk's own: its count does see a timer started on the page.)
            is(await v.page.evaluate(() => (clearTimeout(setTimeout(() => {}, 0)), window.__timers.length > 0)), true, "the walk's own: a timer started on the page is counted");
            await v.page.locator("button[data-act=vote-no]").click();
            await v.page.waitForSelector('.uv-row[data-member="harborcoop"][data-vote="no"]');
            await settled(v);
            is(await timers(v), [], "the timers the site's scripts started for a vote");
        } finally {
            motions.splice(motions.indexOf(timed), 1);
        }
    });

    // FAULT: main.js keeps only a query's first answer (it stops the watch, or does not draw a later answer): the open union page then never shows a change of its members.
    // FAULT: main.js `draw` makes the "Open a union" field anew, or does not give it its focus and its place in the text back: what was being typed is lost at a redraw.
    await step(`${look}: a change of the members of the reader's union shows on its open page and on the start page with nothing pressed, and what is being typed into "Open a union" stays, with its focus`, async () => {
        const erin = union.members.find((x) => x.account === "erin");
        try {
            await go(v, "erin", "?union=tradeunion");
            await v.page.evaluate(() => (window.__sinceLoad = 1));
            is(await v.page.locator('.uv-row[data-member="erin"]').getAttribute("data-votes"), "16", "erin's votes before");
            const before = asks.length;
            erin.votes = 17;
            is(await v.page.evaluate(() => window.__membersChanged("tradeunion")), true, "the walk's own: erin is told of her union");
            await v.page.waitForFunction(() => document.querySelector('.uv-row[data-member="erin"]')?.dataset.votes === "17", null, { timeout: 5000 }).catch(() => {
                throw new Error("erin's row still says 16 votes: the page did not draw the plugin's new answer");
            });
            if (!/5 members · 61 votes · a motion passes at 31/.test(await text(v))) throw new Error("the rule line did not follow");
            is(await v.page.locator(".uv-as").getAttribute("data-votes"), "17", "the votes erin is voting with");
            is([await v.page.evaluate(() => window.__sinceLoad), await checks(v)], [1, 1], "the page was not loaded again, and said check only when it was opened");
            is([...new Set(asks.slice(before).map((a) => a.why))], ["told"], "why the plugin read");
            // The start page, with a name being typed.
            await go(v, "erin", "");
            is(await v.page.locator(".uv-item[data-union] .uv-chip").allInnerTexts(), ["17 votes"], "erin's votes on the start page before");
            await v.page.locator('input[name="union"]').fill("trade");
            await v.page.locator('input[name="union"]').evaluate((box) => box.setSelectionRange(1, 3));
            erin.votes = 18;
            await v.page.evaluate(() => window.__membersChanged("tradeunion"));
            await v.page.waitForFunction(() => document.querySelector(".uv-item[data-union] .uv-chip")?.textContent === "18 votes", null, { timeout: 5000 }).catch(() => {
                throw new Error("the start page still says 17 votes: it did not draw the plugin's new answer");
            });
            is(await v.page.locator('input[name="union"]').inputValue(), "trade", "what was being typed");
            is(await v.page.evaluate(() => ((box) => [document.activeElement === box, box.selectionStart, box.selectionEnd])(document.querySelector('input[name="union"]'))), [true, 1, 3], "the field still has the focus, and its place in the text");
        } finally {
            // (The model is put back whatever happened, and the plugin with it: the steps after this one read it.)
            erin.votes = 16;
            restart();
        }
    });

    // FAULT: main.js reads again by itself (says `check` when the window is shown or gets the focus, as the page did before): a tally then moves under the reader with nothing pressed.
    // FAULT: main.js `send` does not say `check` after a send: neither the reader's own vote nor what others did meanwhile is shown.
    // (The plugin is told nothing here: the walk does not say `__motionSaid`. What the chain tells a member is in a step of its own, further down.)
    await step(`${look}: a vote the plugin was not told of is not shown on an open motion until the reader does something there (the page reads nothing by itself); the reader's own vote then shows both`, async () => {
        const quiet = open("larimerllc", "Paint the door", [], 600);
        try {
            await go(v, "dave", `?motion=${quiet.id}`);
            is(await v.page.locator(".uv-tally").evaluate((t) => [t.dataset.yes, t.dataset.no]), ["0", "0"], "the tally before");
            const before = asks.length;
            quiet.votes.push({ member: "erin", yes: true, when: NOW() });
            // (Nothing tells of a motion. A change of another account's members is not told to dave at all; and the window being shown is nothing to read for.)
            is(await v.page.evaluate(() => window.__membersChanged("harborcoop")), false, "the walk's own: dave is not told of an account that is not his union");
            await v.page.evaluate(() => (document.dispatchEvent(new Event("visibilitychange")), window.dispatchEvent(new Event("focus")), window.dispatchEvent(new Event("pageshow"))));
            await settled(v);
            is(await checks(v), 1, "how often the page said check (once, when it was opened)");
            is(asks.slice(before), [], "what the plugin read with nothing pressed");
            is(await v.page.locator(".uv-tally").evaluate((t) => [t.dataset.yes, t.dataset.no]), ["0", "0"], "the tally after erin voted elsewhere");
            is(await v.page.locator('.uv-row[data-member="erin"]').getAttribute("data-vote"), "", "erin's row after she voted elsewhere");
            await v.page.locator("button[data-act=vote-yes]").click();
            await v.page.waitForSelector('.uv-row[data-member="dave"][data-vote="yes"]');
            await settled(v);
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "36", "yes votes after dave's own vote: his 20 and erin's 16");
            is(await v.page.locator('.uv-row[data-member="erin"]').getAttribute("data-vote"), "yes", "erin's row after dave's own vote");
            is(await checks(v), 2, "how often the page said check (when it was opened, and after the send)");
        } finally {
            motions.splice(motions.indexOf(quiet), 1);
        }
    });

    // FAULT: main.js does not say `check` when a page is opened: a page then shows what the plugin held from before, without what happened meanwhile.
    await step(`${look}: opening a page has the plugin read again, once: a vote cast on another device before a navigation is shown after it`, async () => {
        const late = open("larimerllc", "Buy a ladder", [], 600);
        try {
            await go(v, "dave", `?motion=${late.id}`);
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "0", "yes votes before");
            late.votes.push({ member: "erin", yes: true, when: NOW() });
            const before = asks.length;
            await go(v, "dave", `?motion=${late.id}`);
            // (The walk's own: the plugin held the motion, so only `check` could have read it again.)
            is(asks.slice(before).filter((a) => a.name === "motion" && a.variables.id === String(late.id)).map((a) => a.why), ["check"], "why the plugin read the motion at this opening");
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "16", "yes votes after navigating");
            is(await v.page.locator('.uv-row[data-member="erin"]').getAttribute("data-vote"), "yes", "erin's row after navigating");
            is(await checks(v), 1, "how often the page said check at its opening");
        } finally {
            motions.splice(motions.indexOf(late), 1);
        }
    });

    // FAULT: main.js `send` does not disable the buttons (or `act` draws them enabled while `busy`), or ends `busy` before `check` was answered: a second press sends a second time.
    await step(`${look}: while a vote is being sent, and after it until the plugin has read again, every button is disabled and a second press sends nothing`, async () => {
        const twice = open("erin", "Mend the roof", [], 600);
        // (Until they are taken, nothing is held back.)
        let [letSend, letCheck] = [() => {}, () => {}];
        const buttons = () => v.page.locator("button.uv-btn").evaluateAll((all) => all.map((b) => [b.dataset.act, b.disabled]));
        try {
            await go(v, "harborcoop", `?motion=${twice.id}`);
            const before = sent.length;
            is(await buttons(), [["vote-no", false], ["vote-yes", false]], "the buttons before");
            // From here the walk holds back the answer to the vote, and then what the plugin reads again.
            [letSend, letCheck] = [hold("send"), hold("check")];
            await v.page.locator("button[data-act=vote-yes]").click();
            // The vote is on its way.
            await v.page.waitForFunction(() => document.querySelector("button[data-act=vote-yes]")?.textContent === "Voting…");
            is(await buttons(), [["vote-no", true], ["vote-yes", true]], "the buttons while the vote is being sent");
            await press(v, "button[data-act=vote-yes]");
            await press(v, "button[data-act=vote-no]");
            letSend();
            // The vote was sent, and the plugin has not read again yet.
            await v.page.waitForSelector('#said[data-kind="done"]');
            is(await buttons(), [["vote-no", true], ["vote-yes", true]], "the buttons after the vote was sent, before the plugin has read again");
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "0", "yes votes before the plugin has read again");
            await press(v, "button[data-act=vote-yes]");
            await press(v, "button[data-act=vote-no]");
            letCheck();
            await settled(v);
            is(sends(before), [{ method: "vote", params: [u64(twice.id), true], user: "harborcoop" }], "everything that was sent");
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "6", "yes votes once the plugin has read again");
            is(await buttons(), [], "the buttons after the vote");
        } finally {
            letSend(), letCheck();
            motions.splice(motions.indexOf(twice), 1);
        }
    });

    // FAULT: lib.js `top` does not draw the mark for an answer that is not followed, or main.js does not hand `followed` to it: nothing says that a tally is as of the last read.
    // FAULT: lib.js `top` draws the mark whenever an answer is not known to be followed (`!live`): it then stands on pages that show no answer.
    // FAULT: main.js takes a motion's or a union's page for never kept current (hands `top` false): a member is told "not live" of a tally that changes by itself.
    await step(`${look}: the head says "not live" to somebody the chain tells nothing of the union (no member, or nobody), and not to a member, nor where no answer is shown`, async () => {
        for (const [as, query, what] of [["mallory", "?union=tradeunion", "a union to somebody who is no member"], ["mallory", `?motion=${pay.id}`, "a motion, to somebody who is no member"], [null, `?motion=${pay.id}`, "a motion, to nobody"]]) {
            await go(v, as, query);
            is(await notLive(v), [["no", "not live"]], `the mark on ${what}`);
            is(await v.page.locator(".uv-top .uv-notlive").isVisible(), true, `the mark is to be seen on ${what}`);
        }
        for (const [as, query, what] of [["dave", "", "a member's start page"], ["dave", "?union=tradeunion", "a member's union"], ["dave", `?motion=${pay.id}`, "a motion, to a member"], ["mallory", "", "the start page of somebody who is in no union"], [null, "", "the start page with nobody signed in"], ["dave", "?union=nosuchunion", "the page of a union there is none of"]]) {
            await go(v, as, query);
            is(await notLive(v), [], `the mark on ${what}`);
        }
    });

    // FAULT: main.js sends a motion's id as a JavaScript number (`Number(m.id)`): above 2^53 that is another number, and the vote goes to another motion or to none.
    await step(`${look}: a motion whose number is above 2^53 is voted on by exactly that number`, async () => {
        const big = open("erin", "Count the ballots");
        big.id = "9007199254740993";
        try {
            await go(v, "dave", `?motion=${big.id}`);
            const before = sent.length;
            await v.page.locator("button[data-act=vote-yes]").click();
            await v.page.waitForSelector('.uv-row[data-member="dave"][data-vote="yes"]');
            await settled(v);
            is(sends(before), [{ method: "vote", params: ["9007199254740993n", true], user: "dave" }], "what was sent");
        } finally {
            motions.splice(motions.indexOf(big), 1);
        }
    });

    // FAULT: main.js draws a motion's page from its first answer only, or only after `check`: another member's vote does not show until the person does something.
    await step(`${look}: another member's vote shows on a member's open motion page with nothing pressed; somebody who is no member sees it when the page is opened again`, async () => {
        const shared = open("erin", "Hire a hall");
        try {
            await go(v, "dave", `?motion=${shared.id}`);
            const said = await checks(v);
            shared.votes.push({ member: "erin", yes: true, when: NOW() });
            is(await v.page.evaluate(() => window.__motionSaid("tradeunion")), true, "the walk's own: dave is told of a motion of his union");
            await v.page.waitForSelector('.uv-row[data-member="erin"][data-vote="yes"]');
            await settled(v);
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "16", "yes votes, with nothing pressed");
            is(await checks(v), said, "how often the page said `check`");
            is(await notLive(v), [], "the mark, to a member");
            await go(v, "mallory", `?motion=${shared.id}`);
            shared.votes.push({ member: "franksons", yes: true, when: NOW() });
            is(await v.page.evaluate(() => window.__motionSaid("tradeunion")), false, "the walk's own: mallory is told nothing of a union she is not in");
            await settled(v);
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "16", "yes votes to somebody who is no member, with nothing pressed");
            await go(v, "mallory", `?motion=${shared.id}`);
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "22", "yes votes once the page was opened again");
        } finally {
            motions.splice(motions.indexOf(shared), 1);
        }
    });

    // FAULT: main.js takes a union or a motion that is not there (`union: null`, `motion: null`) for one that is: the page throws, or waits for ever.
    await step(`${look}: a union and a motion that are not there are said so, with the way back`, async () => {
        await go(v, "dave", "?union=nosuchunion");
        is(await v.page.locator(".uv-note.bad").innerText(), "nosuchunion is not a union here.", "a union that is not there");
        is(await v.page.locator("a.uv-back").count(), 1, "the way back from it");
        await go(v, "dave", "?motion=999");
        is(await v.page.locator(".uv-note.bad").innerText(), "There is no motion 999. Motions that ended long ago are not kept.", "a motion that is not there");
        is(await v.page.locator("a.uv-back").count(), 1, "the way back from it");
    });

    // FAULT: main.js opens the start page's query with nobody signed in (the plugin answers "Sign in first.", and the page says it could not be read), or offers a vote to nobody.
    await step(`${look}: with nobody signed in a union and a motion are shown, without a vote; the start page says to sign in and reads nothing`, async () => {
        const fence = open("erin", "Mend the fence", [], 600);
        try {
            restart();
            await go(v, null, "?union=tradeunion");
            is(await v.page.locator(".uv-row").evaluateAll((rows) => rows.map((r) => [r.dataset.member, r.dataset.votes])), [["larimerllc", "12"], ["dave", "20"], ["erin", "16"], ["franksons", "6"], ["harborcoop", "6"]], "members and votes");
            is([await v.page.locator(".uv-row.mine").count(), await v.page.locator(".uv-as").count()], [0, 0], "rows and votes shown as the reader's own, on the union's page");
            await go(v, null, `?motion=${fence.id}`);
            is(await v.page.locator(".uv-tally").evaluate((t) => ({ ...t.dataset })), { yes: "0", no: "0", total: "60", needed: "31" }, "the tally");
            is(await v.page.locator(".uv-row").count(), 5, "the members' rows on the motion");
            is([await v.page.locator(".uv-row.mine").count(), await v.page.locator(".uv-as").count(), await v.page.locator("button.uv-btn").count()], [0, 0, 0], "rows, votes and buttons shown as the reader's own, on the motion");
            if (!/Sign in as a member to vote\./.test(await text(v))) throw new Error("it does not say to sign in as a member");
            const before = asks.length;
            await go(v, null, "");
            if (!/Sign in to see the unions you are a member of and what waits for your vote\./.test(await text(v))) throw new Error("the start page does not say to sign in");
            if (/could not be read/.test(await text(v))) throw new Error("the start page says it could not be read");
            is(await v.page.locator('input[name="union"]').count(), 1, "the way to open a union by its name");
            is(asks.slice(before).filter((a) => a.name === "home"), [], "the start page's query, with nobody signed in");
        } finally {
            motions.splice(motions.indexOf(fence), 1);
        }
    });

    // FAULT: main.js does not draw a query's failure (it waits for ever, or draws the page from nothing), or its "Try again" does not say `check`.
    await step(`${look}: a read that fails is said in the plugin's words with a way to try again, which shows the page once the read answers`, async () => {
        try {
            for (const [query, shows, what] of [["?union=tradeunion", ".uv-body[data-union]", "a union's page"], [`?motion=${pay.id}`, ".uv-body[data-motion]", "a motion's page"], ["", ".uv-body[data-waiting]", "the start page"]]) {
                // (The plugin holds nothing, and its first read of the page fails.)
                restart();
                model.liveFails = "the node did not answer";
                await go(v, "dave", query);
                is(await v.page.locator(".uv-note.bad[role=alert]").allInnerTexts(), ["This page could not be read. the node did not answer"], `what ${what} says`);
                is(await v.page.locator(shows).count(), 0, `${what}, drawn from a read that failed`);
                model.liveFails = null;
                await v.page.locator("button.uv-btn", { hasText: "Try again" }).click();
                await v.page.waitForSelector(shows, { timeout: 5000 }).catch(() => {
                    throw new Error(`${what} was not shown after "Try again"`);
                });
                await settled(v);
                is(await v.page.locator(".uv-note.bad[role=alert]").count(), 0, `what ${what} says after "Try again"`);
            }
        } finally {
            model.liveFails = null;
        }
    });

    await step(`${look}: a query that ended is said so, and "Try again" opens it anew: the page is shown again and is answered again after it`, async () => {
        for (const [query, shows, what] of [["?union=tradeunion", ".uv-body[data-union]", "a union's page"], [`?motion=${pay.id}`, ".uv-body[data-motion]", "a motion's page"]]) {
            await go(v, "dave", query);
            await v.page.waitForSelector(shows);
            const before = await v.page.evaluate(() => window.__walk.watched);
            const ended = await v.page.evaluate(() => window.__ended("the plugin was stopped"));
            if (!(ended > 0)) throw new Error(`${what} had no query open`);
            is(await v.page.locator(".uv-note.bad[role=alert]").allInnerTexts(), ["This page could not be read. the plugin was stopped"], `what ${what} says when its queries ended`);
            // (Nothing arrives on a query that ended: a check alone shows nothing.)
            await v.page.evaluate(() => import("/live.js").then((live) => live.check()));
            await settled(v);
            is(await v.page.locator(shows).count(), 0, `${what}, after a check on queries that ended`);
            await v.page.locator("button.uv-btn", { hasText: "Try again" }).click();
            await v.page.waitForSelector(shows, { timeout: 5000 }).catch(() => {
                throw new Error(`${what} was not shown after "Try again"`);
            });
            await settled(v);
            is(await v.page.locator(".uv-note.bad[role=alert]").count(), 0, `what ${what} says after "Try again"`);
            is(await v.page.evaluate(() => window.__walk.watched) - before, ended, `how many queries ${what} opened anew`);
        }
    });

    await step(`${look}: in a role a send that became a proposal is said calmly as waiting, never as done or as refused, and nothing on the page moves`, async () => {
        const NOTICE = "Proposed for larimerllc — waiting for approval";
        /** Presses `act`, which is to send `method` once, and looks at how the page takes the answer. */
        const calm = async (act, method, what) => {
            const before = sent.length;
            await v.page.locator(`button[data-act=${act}]`).click();
            await v.page.waitForSelector('#said[data-kind="proposed"]');
            await settled(v);
            is(sends(before).map((s) => s.method), [method], `what was sent by ${what}`);
            is(await v.page.locator("#said").evaluateAll((said) => said.map((p) => [p.dataset.kind, p.innerText])), [["proposed", NOTICE]], `the notice after ${what}`);
            is(await v.page.locator("#said.bad").count(), 0, `a refusal's look after ${what}`);
            const all = await text(v);
            if (/Nothing was sent|proposed:/.test(all)) throw new Error(`after ${what} the page frames it as a failure: ${/Nothing was sent|proposed:/.exec(all)[0]}`);
            if (/You voted|Filed as closed|Withdrawn|Carried out|Sent\./.test(all)) throw new Error(`after ${what} the page says it is done: ${/You voted|Filed as closed|Withdrawn|Carried out|Sent\./.exec(all)[0]}`);
        };
        model.inRole = "larimerllc";
        try {
            // A vote: the tally and the member's row are as they were, and the vote can still be cast.
            const roled = open("larimerllc", "Buy a banner", [], 900);
            await go(v, "larimerllc", `?motion=${roled.id}`);
            await calm("vote-yes", "vote", "a vote");
            is(await v.page.locator(".uv-tally").evaluate((t) => [t.dataset.yes, t.dataset.no]), ["0", "0"], "the tally after a vote that is only proposed");
            is(await v.page.locator('.uv-row[data-member="larimerllc"]').getAttribute("data-vote"), "", "the member's own row");
            is(await v.page.locator("button[data-act^=vote]").evaluateAll((all) => all.map((b) => b.disabled)), [false, false], "vote buttons still offered");
            // Withdrawing its own motion: the motion stays open.
            await calm("withdraw", "close", "withdrawing");
            is(await v.page.locator(".uv-body").getAttribute("data-state"), "open", "the motion after a withdrawal that is only proposed");
            // Sending a passed motion: it stays passed and unsent.
            roled.votes.push({ member: "dave", yes: true, when: NOW() }, { member: "erin", yes: true, when: NOW() });
            await go(v, "larimerllc", `?motion=${roled.id}`);
            await calm("execute", "execute", "sending it now");
            is(await v.page.locator(".uv-body").getAttribute("data-state"), "open", "the motion after a send that is only proposed");
            is(await v.page.locator("button[data-act=execute]").count(), 1, "the send still offered");
            await shot(v, "proposed-in-role", look);
            // Filing an ended motion as closed.
            roled.closes = NOW() - 5;
            await go(v, "larimerllc", `?motion=${roled.id}`);
            await calm("close", "close", "filing it as closed");
            is(await v.page.locator("button[data-act=close]").count(), 1, "the filing still offered after a closing that is only proposed");
            if (roled.state !== "open") throw new Error("the walk's own model filed it");
        } finally {
            model.inRole = null;
        }
    });

    await step(`${look}: the ask page shows the whole transaction in its owner's words, the period and the member's votes, and hands back what was typed`, async () => {
        // (The ask page reads the union once and never says `check`: the plugin is to hold nothing from before.)
        restart();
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

    // A MEMBER WHOSE NAME DOES NOT FIT ITS NUMBER (gofractally/psibase#2718). It signs in as `tkbznonku`; the record
    // names it `#lahl5g6q6hxia`; the client plugin's answer, worded by the host, names it `tkbznonku` again and says
    // the record's text beside it (`number`). The pages compare no name with the record: which row is the reader's, the
    // votes it votes with, what it voted and whether a motion is its own are the client plugin's words, and two mentions
    // of one account are matched by the text of its number. Each step below is one place a page shows or relates
    // them; a member whose name reads back (dave) is walked through the same places, and another account whose name is
    // hashed, not a member, is shown nothing as its own. All of it twice: with the plugin's answer worded by NAMES (as
    // the node's host words it), and by the record's texts; `shown` is an account as a page then shows it.
    // FAULT (all of them): a page that finds an account by its `account` text, or by the name signed in with, instead of
    // by `number` and the plugin's own `you`: under one of the two wordings the text is not the one it looks for.
    for (const words of ["names", "numbers"]) {
        const under = `${look}, the plugin's answer worded by ${words}`;
        model.words = words;
        const HASHED = "tkbznonku";
        const OTHER = "mhcfhrdpw";
        const shown = (name) => (words === "names" ? name : written(name));
        const row = (account) => `.uv-row[data-member="${account}"]`;
        const mineOn = () => v.page.locator(".uv-row.mine").evaluateAll((rows) => rows.map((r) => r.dataset.member));
        // (It takes franksons' place, with its 6 votes: the union's totals stay as the steps above read them.)
        const place = union.members.find((x) => x.account === "franksons");
        place.account = written(HASHED);
        // (Another member and another wording, which no event of the chain says: the plugin starts with nothing held.)
        restart();
        const theirs = open("dave", "Hire the hall for June", [], 600);
        const own = open(written(HASHED), "Print the banner", [], 600);

        await step(`${under}: on its union's page a member is shown which row is its own and the votes it votes with, whether its name is hashed or reads back`, async () => {
            for (const [who, votes] of [[HASHED, "6"], ["dave", "20"]]) {
                await go(v, who, "?union=tradeunion");
                is(await mineOn(), [shown(who)], `${who}: the rows marked as its own (a row names its member as the client plugin does)`);
                is(await v.page.locator(".uv-row .uv-who i").evaluateAll((marks) => marks.map((i) => [i.closest(".uv-row").dataset.member, i.textContent])), [[shown(who), "you"]], `${who}: the rows that say "you"`);
                is(await v.page.locator(".uv-as").evaluateAll((as) => as.map((a) => [a.dataset.votes, a.querySelector("b").textContent])), [[votes, who]], `${who}: the votes it is voting with, and as whom (the name signed in with)`);
            }
        });

        await step(`${under}: on a motion a member whose name is hashed has its own row, is offered its vote, and nobody is asked what it is doing itself`, async () => {
            const before = sent.length;
            await go(v, HASHED, `?motion=${theirs.id}`);
            is(await mineOn(), [shown(HASHED)], "the rows marked as its own");
            is(await v.page.locator(`${row(shown(HASHED))} .uv-say`).allInnerTexts(), ["You have not voted"], "its own row");
            is(await v.page.locator(".uv-as").evaluateAll((as) => as.map((a) => a.dataset.votes)), ["6"], "the votes it is voting with");
            is(await v.page.locator("button[data-act^=vote]").count(), 2, "vote buttons");
            if (/You are not a member/.test(await text(v))) throw new Error("it is told it is not a member");
            if (!/Your vote counts for 6 votes/.test(await text(v))) throw new Error("the votes its vote counts for are not said");
            is(await v.page.locator("button[data-act=withdraw]").count(), 0, "the withdrawing of a motion that is dave's");
            is(sent.slice(before).filter((s) => s.method === "seats").map((s) => s.params[1]), [["larimerllc", "dave", "erin", "harborcoop"]], "whose seats were asked about (the record's texts; not the reader's own)");
        });

        await step(`${under}: a member whose name is hashed, deciding through its own service, is shown so on its row to another member, with the way to its page`, async () => {
            model.alsoDeciding = written(HASHED);
            try {
                const before = sent.length;
                await go(v, "dave", `?motion=${own.id}`);
                is(sent.slice(before).filter((s) => s.method === "seats").map((s) => s.params[1]), [["larimerllc", "erin", written(HASHED), "harborcoop"]], "whose seats were asked about (the record's texts)");
                is(await v.page.locator(row(shown(HASHED))).getAttribute("data-seat"), "deciding", "the seat on the row of the member whose name is hashed");
                if (!/deciding — 1 more manager needed/.test(await v.page.locator(`${row(shown(HASHED))} .uv-say`).innerText())) throw new Error(`its line: ${await v.page.locator(`${row(shown(HASHED))} .uv-say`).innerText()}`);
                is(await v.page.locator(`${row(shown(HASHED))} a.open`).innerText(), `Open ${shown(HASHED)}'s page ›`, "the way to its page, named as the client plugin names the member");
                is(await v.page.locator(row("erin")).getAttribute("data-seat"), "none", "a member that is deciding nothing");
            } finally {
                model.alsoDeciding = null;
            }
        });

        await step(`${under}: a member whose name is hashed votes once and is told what it voted, with the votes it holds, and its own row says the vote to it and to another member`, async () => {
            const before = sent.length;
            await go(v, HASHED, `?motion=${theirs.id}`);
            is(await v.page.locator("button[data-act=vote-yes]").count(), 1, "the vote offered to it");
            await v.page.locator("button[data-act=vote-yes]").click();
            await v.page.waitForSelector("#said");
            await settled(v);
            is(sends(before), [{ method: "vote", params: [u64(theirs.id), true], user: HASHED }], "what was sent");
            if (!/You voted yes with 6 votes/.test(await text(v))) throw new Error("it does not say the vote");
            is(await v.page.locator("button[data-act^=vote]").count(), 0, "vote buttons after voting");
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "6", "yes votes");
            // (The vote is in the motion's record under the text of the member's number; the row is the plugin's member.)
            is(await v.page.locator(".uv-row").evaluateAll((rows) => rows.map((r) => [r.dataset.member, r.dataset.vote])), [["larimerllc", ""], ["dave", ""], ["erin", ""], [shown(HASHED), "yes"], ["harborcoop", ""]], "each member's row and the vote on it, as the member itself reads the motion");
            is(await v.page.locator(`${row(shown(HASHED))} .uv-say`).innerText(), "Yes", "its own row");
            await go(v, "dave", `?motion=${theirs.id}`);
            is(await v.page.locator(".uv-row").evaluateAll((rows) => rows.map((r) => [r.dataset.member, r.dataset.vote])), [["larimerllc", ""], ["dave", ""], ["erin", ""], [shown(HASHED), "yes"], ["harborcoop", ""]], "the same as dave reads it");
        });

        await step(`${under}: the motion a member whose name is hashed moved offers it the withdrawing, and offers it to nobody else`, async () => {
            await go(v, HASHED, `?motion=${own.id}`);
            is(await v.page.locator("button[data-act=withdraw]").count(), 1, "the withdrawing, to its mover");
            for (const other of ["dave", OTHER]) {
                await go(v, other, `?motion=${own.id}`);
                is(await v.page.locator("button[data-act=withdraw]").count(), 0, `the withdrawing, to ${other}`);
            }
        });

        await step(`${under}: the start page lists a member's union with the votes it holds there, whether its name is hashed or reads back`, async () => {
            for (const [who, votes] of [[HASHED, "6 votes"], ["dave", "20 votes"]]) {
                await go(v, who, "");
                is(await v.page.locator(".uv-item[data-union]").evaluateAll((items) => items.map((i) => [i.dataset.union, i.querySelector(".uv-chip").textContent])), [["tradeunion", votes]], `${who}: its unions, each with the votes it holds there`);
            }
        });

        await step(`${under}: another account whose name is hashed, not a member, is shown no row, no votes and no vote as its own`, async () => {
            await go(v, OTHER, "?union=tradeunion");
            is(await mineOn(), [], "the rows marked as its own, on the union's page");
            is(await v.page.locator(".uv-as").count(), 0, "votes to vote with");
            await go(v, OTHER, `?motion=${theirs.id}`);
            is(await mineOn(), [], "the rows marked as its own, on the motion");
            is(await v.page.locator("button[data-act^=vote]").count(), 0, "vote buttons");
            if (!/You are not a member of tradeunion/.test(await text(v))) throw new Error("it does not say why");
            if (/You voted/.test(await text(v))) throw new Error("the member's vote is said as its own");
            await go(v, OTHER, "");
            is(await v.page.locator(".uv-item[data-union]").count(), 0, "unions listed as its own");
        });

        await step(`${under}: the ask page tells a member whose name is hashed the votes its yes goes with, as it tells one whose name reads back; and somebody who is not a member that it is not one`, async () => {
            const asked = async (parent) => {
                await v.page.goto(`${HOME}/`);
                await v.page.evaluate((p) => window.show(p), parent);
                const ask = v.page.frameLocator("#ask");
                await ask.locator("form.uv-body").waitFor();
                return [await ask.locator(".uv-check").innerText(), await ask.locator(".uv-fee").innerText()];
            };
            // (Home says the member by its name; the union the page reads says its members by `#…`.)
            for (const [parent, votes] of [[HASHED, 6], ["dave", 20]]) is(await asked(parent), [`Vote yes with ${parent}'s ${votes} votes as the motion opens`, `Members vote by votes held. ${parent} holds ${votes} of 60 votes; a motion passes at 31.`], `what ${parent} is told`);
            for (const parent of [OTHER, "mallory"]) is(await asked(parent), [`Vote yes for ${parent} as the motion opens`, `${parent} is not a member of tradeunion: only a member opens a motion.`], `what ${parent}, not a member, is told`);
        });

        await step(`${under}: a union whose name is hashed is listed as the client plugin names it and opened by that; the start page and its own page show a change of its members with nothing pressed; and a motion's way back leads to it`, async () => {
            const name = union.account;
            const dave = union.members.find((x) => x.account === "dave");
            const erin = union.members.find((x) => x.account === "erin");
            const chip = () => v.page.locator(".uv-item[data-union] .uv-chip").allInnerTexts();
            // (The union is now the account `mhcfhrdpw`, which the record names by the text of its number.)
            union.account = written(OTHER);
            restart();
            const moved = open("dave", "Move the office", [], 600);
            try {
                await go(v, "dave", "");
                is(await v.page.locator(".uv-item[data-union]").evaluateAll((items) => items.map((i) => i.dataset.union)), [shown(OTHER)], "the union in the list, as the client plugin names it");
                // The start page shows a change of that union's members, which the chain says by the text of its number.
                is(await chip(), ["20 votes"], "dave's votes there before");
                try {
                    dave.votes = 21;
                    is(await v.page.evaluate((account) => window.__membersChanged(account), written(OTHER)), true, "the walk's own: dave is told of his union");
                    await v.page.waitForFunction(() => document.querySelector(".uv-item[data-union] .uv-chip")?.textContent === "21 votes", null, { timeout: 5000 }).catch(() => {
                        throw new Error("the start page still says 20 votes: it did not draw the plugin's new answer");
                    });
                } finally {
                    dave.votes = 20;
                }
                await go(v, "dave", "");
                await v.page.locator(`.uv-item[data-union="${shown(OTHER)}"]`).click();
                await v.page.waitForSelector(`.uv-body[data-union="${shown(OTHER)}"]`, { timeout: 5000 }).catch(() => {
                    throw new Error(`the list's way to the union led to ${v.page.url()}, which does not show it`);
                });
                await settled(v);
                is(new URL(v.page.url()).searchParams.get("union"), shown(OTHER), "the address the list led to");
                is(await mineOn(), ["dave"], "dave's row there");
                // A motion names its union as the plugin words it: by the record's text, its way back has `#` in it.
                await go(v, "dave", `?motion=${moved.id}`);
                await v.page.locator("a.uv-back").click();
                await v.page.waitForSelector(`.uv-body[data-union="${shown(OTHER)}"]`, { timeout: 5000 }).catch(() => {
                    throw new Error(`the motion's way back to its union led to ${v.page.url()}, which does not show it`);
                });
                await settled(v);
                is(new URL(v.page.url()).searchParams.get("union"), shown(OTHER), "the address the motion's way back led to");
                is(await mineOn(), ["dave"], "dave's row there");
                // The union's own page, asked for by its name.
                await go(v, "erin", `?union=${OTHER}`);
                is(await v.page.locator(".uv-top h1").innerText(), shown(OTHER), "the head, as the client plugin names the union");
                try {
                    erin.votes = 19;
                    await v.page.evaluate((account) => window.__membersChanged(account), written(OTHER));
                    await v.page.waitForFunction(() => document.querySelector('.uv-row[data-member="erin"]')?.dataset.votes === "19", null, { timeout: 5000 }).catch(() => {
                        throw new Error("erin's row still says 16 votes: the page did not draw the plugin's new answer");
                    });
                } finally {
                    erin.votes = 16;
                }
            } finally {
                union.account = name;
                motions.splice(motions.indexOf(moved), 1);
                restart();
            }
        });

        place.account = "franksons";
        model.words = "names";
        restart();
    }

    // FAULT: main.js `memberRow` finds a member's vote by the `account` texts (`v.member === x.account`) instead of by `number`: where the two answers word the member differently, its vote is not on its row.
    await step(`${look}: a member's vote is on its row where the motion and the union's members word that member differently (the two are matched by the text of the number)`, async () => {
        const HASHED = "tkbznonku";
        const place = union.members.find((x) => x.account === "franksons");
        place.account = written(HASHED);
        model.words = "mixed";
        restart();
        const mixed = open("dave", "Sweep the yard", [[written(HASHED), true]], 600);
        try {
            await go(v, "dave", `?motion=${mixed.id}`);
            // (The rows are the union's members, in names; the motion's votes say the member as the record writes it.)
            is(await v.page.locator(".uv-row").evaluateAll((rows) => rows.map((r) => [r.dataset.member, r.dataset.vote])), [["larimerllc", ""], ["dave", ""], ["erin", ""], [HASHED, "yes"], ["harborcoop", ""]], "each member's row and the vote on it");
            is(await v.page.locator(`.uv-row[data-member="${HASHED}"] .uv-say`).innerText(), "Yes", "the row of the member whose name is hashed");
            is(await v.page.locator(".uv-tally").getAttribute("data-yes"), "6", "yes votes");
        } finally {
            motions.splice(motions.indexOf(mixed), 1);
            place.account = "franksons";
            model.words = "names";
            restart();
        }
    });

    // FAULT: a page (site/*.js) that asks the query service itself (`fetch("/graphql")`, `/pql`) instead of reading the client plugin's live queries: the walk refuses it and lists it here.
    await step(`${look}: no page asked the query service, nothing the pages asked for was outside the site, and no script failed`, async () => is(v.problems, [], "problems"));
    await v.close();
}
await browser.close();
console.log(failed ? `${failed} FAILED` : "all steps passed");
console.log(`pictures: ${SHOTS}`);
process.exit(failed ? 1 : 0);
