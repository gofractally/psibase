// THE PAGES' WALK, ON DUMMY HOOKS. Union Vote's site (../site) in a headless browser, with the network played by
// this script, AND ENTERED BY HOME: an app is used in Home, never at its own address (gofractally/psibase#2892), so
// the walk's own Home (`HOME_PAGE`: a frame of the app for the place its address names, as Home's page makes one)
// is where every page is opened, and what is pressed and read is in that frame (../../Home/ui/e2e/in-home.mjs).
// The network is played by this script: nothing is listened on and nothing leaves the machine (every request of the page is answered here,
// by `route`). What the query service and the plugin would answer comes from a small model below that keeps the
// service's own rule (yes votes x 2 > all votes). It checks what the pages DRAW and SEND; the service, the query
// service and the plugin are checked by their own tests, and a live node by a later walk.
//
// AN ACCOUNT IS A NUMBER (gofractally/psibase#2718). The record names every account by the text of its number;
// somebody signs in with a NAME. For most the two are one text; for an account whose name does not fit the number
// the record's text is `#` and 13 characters. The model keeps the record's texts and knows which name says which
// (`WRITTEN`, checked against the tree's own names coder before anything is walked), as the query service and the
// client plugin know it by number.
//
// WHICH TEXT A PAGE IS HANDED DEPENDS ON WHO ANSWERS (seen on a node, 20 Dec 2026; this walk had it wrong before,
// and so did not see the fault). The page's own request to the query service (`/graphql`) is answered with the text
// of each account's NUMBER, and an event names a union so. What the CLIENT PLUGIN answers comes through the
// network's host, which words every account of the plugin's reads by its NAME where the service has the packed door
// (it has), and hands on the service's own text, the number's, where a question goes by the text door. The walk
// answers each as the node does: `answer` in the record's texts; `client` in names or (`model.words`) in the
// record's texts, with the text of the number beside (`number`), which is the plugin's own word. A page is to hold
// under both: the steps about an account whose name does not fit its number are walked once for each.
//
//   cd <a directory with node_modules/playwright-core> && [ENGINE=webkit] node <this file> [site-dir]
//   ENGINE=webkit: in Playwright's WebKit (which is not Safari); else in Chromium. One engine a run.
//   SHOTS=<dir> for the pictures; CHROME=<path> for another browser; CODEC=<path> for the names coder
//   (packages/shared-ui/lib/account-codec.ts), where this file is not run from its place in the tree;
//   LIBRARY=<path> for the network's library as it is built (common-lib's dist/common-lib.js), likewise.
import fs from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { chromium, webkit } from "playwright-core";

import { appIn } from "../../Home/ui/e2e/in-home.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const SITE = path.resolve(process.argv[2] ?? path.join(here, "../site"));
const SHOTS = process.env.SHOTS ?? path.join(os.tmpdir(), "union-vote-walk");
fs.mkdirSync(SHOTS, { recursive: true });
const ROOT = "uvwalk.localhost";
const APP = `https://union-vote.${ROOT}`;
const HOME = `https://home.${ROOT}`;
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
/** The names coder: the tree's own, which the network's library exports to a page (node runs it as it is; a page is served it with its types taken out). */
const CODEC = path.resolve(process.env.CODEC ?? path.join(here, "../../../shared-ui/lib/account-codec.ts"));
const { accountName, accountNumber } = await import(pathToFileURL(CODEC).href);
const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
/**
 * THE NETWORK'S LIBRARY AS IT IS BUILT (common-lib's `yarn build`): the file a node serves a page as
 * /common/common-lib.js. The walk's stand-in for it (stub-common-lib.js) plays the network, and hands on from this
 * file what is not to be played: whether a question's buttons have stood still (`standing`, `STANDING_MS`).
 */
const LIBRARY = path.resolve(process.env.LIBRARY ?? path.join(here, "../../CommonApi/common/packages/common-lib/dist/common-lib.js"));
if (!fs.existsSync(LIBRARY)) {
    console.error(`not started: the network's library is not built (${LIBRARY}): \`yarn build\` in packages/user/CommonApi/common/packages/common-lib, or LIBRARY=<its dist/common-lib.js>`);
    process.exit(2);
}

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
/** An account as the network's host words it in what the client plugin reads: by its name, or by the record's text (`model.words`). */
const worded = (text) => (model.words === "names" ? named(text) : written(text));
/** Whether two texts say one account. */
const same = (a, b) => !!a && !!b && written(a) === written(b);
// (The walk's names are what it takes them for, by the coder: every other name it uses reads back as itself.)
for (const name of ["tradeunion", "larimerllc", "dave", "erin", "franksons", "harborcoop", "mallory", ...Object.keys(WRITTEN)]) {
    const text = accountName(accountNumber(name));
    if (text !== written(name)) throw new Error(`the walk takes ${name} to be written ${written(name)}; the names coder says ${JSON.stringify(text)}`);
}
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
    if (/\bunion\(/.test(query)) data.union = same(arg("union", "account"), union.account) ? unionView() : null;
    if (/\bmotion\(/.test(query)) data.motion = ((m) => (m ? view(m) : null))(motions.find((m) => String(m.id) === arg("motion", "id")));
    if (/\bmotionsOf\(/.test(query)) data.motionsOf = same(arg("motionsOf", "account"), union.account) ? motions.map(view).reverse() : [];
    if (/\bawaiting\(/.test(query)) data.awaiting = ((who) => (union.members.some((x) => same(x.account, who)) ? motions.filter((m) => m.state === "open" && NOW() < m.closes && !m.votes.some((v) => same(v.member, who))).map(view).reverse() : []))(arg("awaiting", "member"));
    if (/\bunionsOf\(/.test(query)) data.unionsOf = union.members.some((x) => same(x.account, arg("unionsOf", "member"))) ? [unionView()] : [];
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
            if (model.askFails) return { error: model.askFails };
            // (The real plugin packs the record; the walk only needs bytes that say the same.)
            return { value: [...new TextEncoder().encode(JSON.stringify({ title: params[0], voteYes: params[1] }))] };
        default:
            return { error: `no such method: ${method}` };
    }
};
/** (`askFails`: the plugin refuses the question's answer in these words. `askKept`: its answer to that is kept back until this has come about.) */
const model = { user: null, llcDeciding: false, alsoDeciding: null, sendFails: false, askFails: "", askKept: null, inRole: null, words: "names" };
/**
 * THE APP'S CLIENT PLUGIN, as a page calls it (`clientPlugin().call`), THROUGH THE NETWORK'S HOST: a union as `user`
 * reads it. Which member the reader is (`you`), the votes it holds (`yours`), what it voted (`voted`) and whether it
 * moved a motion (`you_moved`) are said BY NUMBER. A union is answered under the text it was asked for by. Its
 * members and its motions' movers are worded as the host words them (`worded`), and each member and the union has
 * the text of its number beside it (`number`). (`packages/user/UnionVote/client-plugin`, whose own tests check it.)
 */
const unionAs = (account, user) => {
    if (!same(account, union.account)) return { account, found: false, members: [], total: 0, needed: 0, period: 0, yours: 0, motions: [], number: written(account) };
    const u = unionView();
    const members = union.members.map((x) => ({ account: worded(x.account), votes: x.votes, you: same(x.account, user), number: x.account }));
    const said = (m) => ((vote) => (vote ? (vote.yes ? "yes" : "no") : ""))(m.votes.find((v) => same(v.member, user)));
    return { account, found: true, members, total: Number(u.totalVotes), needed: Number(u.needed), period: union.period, yours: members.find((x) => x.you)?.votes ?? 0, motions: motions.map(view).reverse().map((m) => ({ id: Number(m.id), title: m.title, proposer: worded(m.proposer), state: m.state, passed: m.passed, yes: Number(m.yes), no: Number(m.no), total: Number(m.total), needed: Number(m.needed), closes: m.closes, seconds_left: m.secondsLeft, voted: said(m), you_moved: same(m.proposer, user) })), number: union.account };
};
const client = ({ method, args, user }) => {
    if (method === "union") return typeof args?.account === "string" && /^#?[a-z0-9-]+$/.test(args.account) ? { value: unionAs(args.account, user) } : { error: `${JSON.stringify(args?.account)} is not an account name` };
    // (The reader's unions: each asked for by the text the host worded it with.)
    if (method === "unions") return !user ? { error: "sign in first" } : { value: union.members.some((x) => same(x.account, user)) ? [unionAs(worded(union.account), user)] : [] };
    return { error: `no such method: ${method}` };
};

// --------------------------------------------------------------- the browser

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const HOME_PAGE = `<!doctype html><meta charset="utf-8"><title>Home (the walk's)</title><body style="margin:0;background:#222">
<div id="stage"></div><iframe id="ask" style="width:100%;height:100vh;border:0"></iframe><script>
// THE APP'S PLACE THIS ADDRESS NAMES (/@union-vote<path>, as Home's own page reads it): the app's page there, in a
// frame of the stage. Any other address of Home's: no app, and the ask window's frame, which \`show\` fills.
const place = /^\\/@union-vote(\\/.*)?$/.exec(location.pathname);
if (place) {
  const app = document.createElement("iframe");
  app.dataset.app = "union-vote"; app.style = "width:100%;height:100vh;border:0";
  app.src = "${APP}" + (place[1] ?? "/") + location.search + location.hash;
  document.getElementById("stage").append(app);
  document.getElementById("ask").remove();
}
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

const browser = ENGINE === "webkit" ? await webkit.launch({ headless: true }) : await chromium.launch({ executablePath: exe, headless: true });
/**
 * A visitor: a window of its own. `clock`: THE PAGES' CLOCK IS THE WALK'S (Playwright's own: the pages' timers and
 * `performance.now`), stopped before anything loads and moved on only by `tab.clock.runFor(ms)`, so that "before the
 * moment is over" and "when it is" are said by the walk and not by how fast this machine is. And each timer a page
 * arms is noted (`window.__armed`: its milliseconds), for what a page must NOT arm.
 */
const visitor = async ({ width, scheme, clock = false }) => {
    const context = await browser.newContext({ viewport: width === "narrow" ? { width: 390, height: 844 } : { width: 1200, height: 900 }, deviceScaleFactor: 2, colorScheme: scheme });
    if (clock) {
        const from = Date.now();
        await context.clock.install({ time: from });
        await context.clock.pauseAt(from + 60000);
        // (After the clock: the timers noted are the ones armed on it.)
        await context.addInitScript(() => {
            const arm = window.setTimeout;
            window.__armed = [];
            window.setTimeout = (run, ms, ...more) => (window.__armed.push(ms), arm.call(window, run, ms, ...more));
        });
    }
    const problems = [];
    // (Everything is answered here, at once: what has not come after a few seconds is not coming.)
    context.setDefaultTimeout(8000);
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
        if (url.pathname === "/__walk/client") {
            // (The client plugin reads the same node: while it is `behind`, as of the block before, unless the host
            // says the page's floor, which it holds for the page.)
            const call = JSON.parse(route.request().postData());
            const erin = union.members.find((x) => x.account === "erin");
            const now = erin.votes;
            behind.floors.push(call.floor ? String(call.floor) : "");
            if (behind.on && !(Number(call.floor) >= chain.block)) erin.votes = behind.votes;
            const reply = client(call);
            erin.votes = now;
            return json(reply);
        }
        if (url.pathname === "/__walk/who") return json({ user: model.user });
        if (url.pathname === "/__walk/plugin") {
            const call = JSON.parse(route.request().postData());
            const reply = plugin(call);
            if (call.method === "ask-said") await model.askKept;
            return json(reply);
        }
        if (url.pathname === "/common/common-lib.js") return route.fulfill({ contentType: "text/javascript", body: fs.readFileSync(path.join(here, "stub-common-lib.js")) });
        // (The library as it is built, for what the stand-in hands on from it.)
        if (url.pathname === "/__walk/common-lib.js") return route.fulfill({ contentType: "text/javascript", body: fs.readFileSync(LIBRARY) });
        // (The names coder and the files beside it that it imports: the tree's own, the types taken out.)
        if (/^\/common\/account-[a-z]+\.ts$/.test(url.pathname) && fs.existsSync(path.join(path.dirname(CODEC), path.basename(url.pathname)))) return route.fulfill({ contentType: "text/javascript", body: stripTypeScriptTypes(fs.readFileSync(path.join(path.dirname(CODEC), path.basename(url.pathname)), "utf8")) });
        if (url.pathname === "/common/preferences.js") return route.fulfill({ contentType: "text/javascript", body: "" });
        const file = path.join(SITE, url.pathname === "/" ? "index.html" : url.pathname);
        if (!file.startsWith(SITE) || !fs.existsSync(file)) return problems.push(`not in the site: ${url.pathname}`), route.fulfill({ status: 404, body: "" });
        return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: fs.readFileSync(file), headers: { "Content-Security-Policy": fs.readFileSync(path.join(SITE, "_csp"), "utf8").trim().replaceAll("{{root}}", ROOT) } });
    });
    const tab = await context.newPage();
    tab.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
    // (A picture's own line in Playwright's WebKit is not the page's: `PICTURES_OWN`.)
    const taking = { pictures: 0 };
    tab.on("console", (m) => m.type() === "error" && !(ENGINE === "webkit" && taking.pictures > 0 && PICTURES_OWN.test(m.text())) && problems.push(`console: ${m.text()}`));
    // `page`: the tab, answering as the app's document while Home shows it (in-home.mjs `asPage`). `tab`: the tab
    // itself, for what is Home's own (the ask window's frame, what Home heard).
    const app = appIn(tab, "union-vote", ROOT);
    return { page: app.asPage(), tab, app, problems, taking, close: () => context.close() };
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
/** A place of the app, opened in Home (`/@union-vote/<query>`), signed in as `as`: returns when the app's page has drawn there. */
const go = async (v, as, query) => ((model.user = as), await v.tab.goto(`${HOME}/@union-vote/${query}`), await v.app.shown(), await v.page.waitForSelector(".uv-body"));
/**
 * A PICTURE'S OWN LINE IN PLAYWRIGHT'S WEBKIT. To take a picture there Playwright puts a style sheet of its own into
 * the page for a moment; the site's policy refuses it (`style-src 'self'`: _csp), and WebKit says so on the console.
 * That line is the picture's and not the page's: it is not counted WHILE A PICTURE IS BEING TAKEN in that engine
 * (`taking`), and is a problem like any other at every other time, and in Chromium always.
 */
const PICTURES_OWN = /^Refused to apply a stylesheet because its hash, its nonce, or 'unsafe-inline' does not appear in the style-src directive/;
const shot = async (v, name, look) => {
    v.taking.pictures += 1;
    try {
        await v.page.screenshot({ path: path.join(SHOTS, `social-unionvote-${name}-${look}.png`), fullPage: true });
    } finally {
        v.taking.pictures -= 1;
    }
};
const text = (v) => v.page.locator("#page").innerText();
/**
 * What the walk's Home heard that is THE QUESTION'S PAGE'S OWN. The library that page reads (stub-common-lib.js: the
 * built one, for `standing`) says three words of its own to Home besides, as it does on a node: the page's height,
 * its place, and a greeting asked for. Any other word is the page's.
 */
const LIBRARYS = ["height", "route", "ask-word"];
const pagesOwn = (m) => !LIBRARYS.includes(m.type);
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

    await step(`${look}: the app's own address typed into the tab is not where it is used: the tab is Home's, at the same place, with the union's page in Home's frame; and the ask page's own address leads to Home with the app's front page`, async () => {
        model.user = "dave";
        await v.tab.goto(`${APP}/?union=tradeunion`).catch(() => null);
        await v.tab.waitForURL(`${HOME}/@union-vote/?union=tradeunion`);
        await v.app.shown();
        is(v.app.where(), "home", "where the app's page is");
        is(`${v.app.at().pathname}${v.app.at().search}`, "/?union=tradeunion", "the app's own address in Home's frame");
        await v.page.waitForSelector(".uv-body");
        await v.tab.goto(`${APP}/ask.html?account=tradeunion`).catch(() => null);
        await v.tab.waitForURL(`${HOME}/@union-vote/`);
        await v.app.shown();
        is(`${v.app.at().pathname}${v.app.at().search}`, "/", "the app's own address in Home's frame, from the ask page's");
    });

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
        await v.tab.goto(`${HOME}/`);
        await v.tab.evaluate(() => window.show("larimerllc"));
        const ask = v.tab.frameLocator("#ask");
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
        await v.tab.waitForFunction(() => window.heard.some((m) => m.type === "wrap-said"));
        const heard = (await v.tab.evaluate(() => window.heard)).filter(pagesOwn);
        is(heard.map((m) => m.type), ["wrap-ready", "render-action", "wrap-said"], "what the page told Home, in order");
        const back = JSON.parse(Buffer.from(heard.at(-1).said, "hex").toString());
        is(back, { title: "Strike leaflets for Saturday", voteYes: true }, "what it handed back");
    });

    // CONTINUE TAKES NO PRESS UNTIL IT HAS STOOD STILL (gofractally/psibase#2945). Home shows this page in a frame
    // that Home sizes, and the page can be scrolled in it: a press on its way to Continue can land where something
    // else stands by then. So Continue takes a press only once it has stood where it is for the library's moment
    // (`STANDING_MS`); Enter in the title field is a press on it, and is held the same; and the press itself looks
    // again. WHETHER IT HAS STOOD is judged here by the library's OWN `standing` (stub-common-lib.js), on a clock the
    // walk holds (`visitor`, `clock`). WHAT IS THE WALK'S PLAY: the heights its Home gives the frame, the scrolling,
    // and what the plugin answers and when (`model.askFails`, `model.askKept`). Walked for a member whose name reads
    // back and for one whose name is hashed. NOT WALKED: Enter in the same instant as a move (a key cannot be made
    // to arrive in the same turn of the page as a scroll; it arrives where the press does, which is walked so).
    const WINDOW = width === "narrow" ? 844 : 900;
    /** By how much the walk's Home makes the frame taller, and the height of a frame too short to show Continue. */
    const [TALLER, SHORT] = [120, 300];
    /** Continue as the page holds it: taking no press, and drawn as the site draws such a button (uv.css, `.uv-btn:disabled`); and as it is when it takes one. */
    const [HELD, LIVE] = [[true, "0.5"], [false, "1"]]; // prettier-ignore
    /** The question put to `parent`, in a frame `tall` px high, and what a step does with it. */
    const question = async (parent, tall) => {
        const q = await visitor({ width, scheme, clock: true });
        const ask = q.tab.frameLocator("#ask");
        try {
            await q.tab.goto(`${HOME}/`);
            await q.tab.evaluate((px) => void (document.getElementById("ask").style.height = `${px}px`), tall);
            await q.tab.evaluate((p) => window.show(p), parent);
            await ask.locator("form.uv-body").waitFor();
        } catch (e) {
            // (A question that was not drawn: its window is closed here, there is nobody else to.)
            await q.close();
            throw e;
        }
        const page = q.tab.frame({ url: /\/ask\.html/ });
        const button = ask.locator("button[data-act=continue]");
        /** The library's moment, read of the library the page has. */
        const MS = await page.evaluate(async () => (await import("/common/common-lib.js")).STANDING_MS);
        if (!(Number.isInteger(MS) && MS > 1)) throw new Error(`the walk's play is off: the library's moment is ${JSON.stringify(MS)}`);
        /** What `does` (in Home's page or the question's, with `arg`) brings about, awaited until the question's page has been told of it (`event` of its window). */
        const told = async (event, where, does, arg) => {
            await page.evaluate((event) => ((window.__told = false), addEventListener(event, () => (window.__told = true), { once: true })), event);
            await where.evaluate(does, arg);
            await page.waitForFunction(() => window.__told === true);
        };
        return {
            ...q,
            ask,
            page,
            button,
            MS,
            /** The pages' clock, moved on. */
            passes: (ms) => q.tab.clock.runFor(ms),
            held: () => button.evaluate((b) => [b.disabled, getComputedStyle(b).opacity]),
            /**
             * How often the page has asked its plugin to hand the answer on. Counted once a request of the page's
             * that was made AFTER whatever came before has been answered: the walk hears a page's requests in the
             * order they were made, so nothing of before is still on its way.
             */
            asked: async () => (await page.evaluate(() => fetch("/__walk/who", { method: "POST", body: "{}" }).then((reply) => reply.ok)), sent.filter((s) => s.method === "ask-said").length),
            /**
             * A PRESS WHERE CONTINUE IS DRAWN, as a finger makes it: at its middle, in the window, whatever the button
             * says of itself. (A locator's click waits for a button to take a press: this is the press that does not
             * wait.) The walk's own part is checked first: the button is in what the frame shows, nothing over it.
             */
            press: async () => {
                const [box, shows] = [await button.boundingBox(), await q.tab.locator("#ask").boundingBox()];
                const onTop = await button.evaluate((b) => ((r) => ((at) => at === b || b.contains(at))(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)))(b.getBoundingClientRect()));
                const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
                if (!onTop || y <= shows.y || y >= Math.min(shows.y + shows.height, WINDOW)) throw new Error(`the walk's play is off: Continue is not in what the frame shows (its middle at y ${Math.round(y)}; the frame from ${Math.round(shows.y)} to ${Math.round(shows.y + shows.height)})`);
                await q.tab.mouse.click(x, y);
            },
            /** Whether Continue is in what the frame shows. */
            inView: async () => ((box, shows) => box.y >= shows.y && box.y + box.height <= shows.y + shows.height)(await button.boundingBox(), await q.tab.locator("#ask").boundingBox()),
            /** The walk's Home gives the frame another height. */
            tall: (px) => told("resize", q.tab, (px) => void (document.getElementById("ask").style.height = `${px}px`), px),
            /** The page is scrolled, as far down as it goes (`down`) or back to its top. */
            scrolled: (down) => told("scroll", page, (down) => scrollTo({ top: down ? document.documentElement.scrollHeight : 0, behavior: "instant" }), down),
            /** What the page handed Home, once it has ("nothing": it has not in the time a step waits). */
            handedBack: () =>
                q.tab.waitForFunction(() => window.heard.some((m) => m.type === "wrap-said")).then(
                    async () => JSON.parse(Buffer.from(await q.tab.evaluate(() => window.heard.find((m) => m.type === "wrap-said").said), "hex").toString()),
                    () => "nothing",
                ),
        };
    };
    for (const [parent, kind] of [["dave", "whose name reads back"], ["tkbznonku", "whose name is hashed"]]) {
        // (The member whose name is hashed takes franksons' place, as in the steps below: the record names it by the text of its number.)
        const place = union.members.find((x) => x.account === "franksons");
        /**
         * One question put to the member, and walked to its end. EVERYTHING THAT IS NOT AS IT SHOULD BE IS SAID, not
         * only the first (`holds` notes it and the walk goes on): a button that is held shows it AND takes no press
         * AND lets no Enter through, and a page that fails one of the three is to be told which.
         */
        const asMember = async (run) => {
            if (parent !== "dave") place.account = written(parent);
            const wrong = [];
            const holds = (got, want, what) => {
                if (JSON.stringify(got) !== JSON.stringify(want)) wrong.push(`${what}: ${JSON.stringify(got)}, not ${JSON.stringify(want)}`);
            };
            /** The plugin's answer to the question is kept back from now on (`keep`), until `letGo`. */
            let letGo = () => {};
            const keep = () => {
                model.askKept = new Promise((gone) => (letGo = () => ((model.askKept = null), gone())));
                return () => letGo();
            };
            let q;
            try {
                await run((tall) => question(parent, tall).then((made) => (q = made)), holds, keep);
                holds(q.problems, [], "problems");
            } catch (e) {
                wrong.push(String(e.message ?? e).split("\n")[0]);
            } finally {
                place.account = "franksons";
                model.askFails = "";
                letGo();
                await q?.close();
            }
            if (wrong.length) throw new Error(wrong.join(" || "));
        };

        await step(`${look}: asked of a member ${kind}, Enter in the title field and a press on Continue hand nothing on until Continue has stood still for the library's moment, while the title and the yes are the person's all along; Continue is held again when Home makes the frame taller, and when the page's own line comes above it; and once the page has handed on, it watches no more`, () =>
            asMember(async (put, holds, keep) => {
                // (The plugin refuses whatever it is asked until the walk says otherwise: an asking that should not be is counted, and hands nothing on.)
                model.askFails = "tradeunion has a motion of that title";
                const q = await put(WINDOW - TALLER);
                holds(await q.held(), HELD, "Continue as the question is drawn");
                holds([await q.ask.locator("#title").isEditable(), await q.ask.locator("#vote-yes").isEnabled()], [true, true], "whether the title can be typed and the yes taken off while Continue is held");
                await q.ask.locator("#title").fill("Strike leaflets for Saturday");
                await q.ask.locator("#vote-yes").uncheck();
                let before = await q.asked();
                await q.ask.locator("#title").press("Enter");
                holds((await q.asked()) - before, 0, "how often Enter in the title field had the plugin asked while Continue was held");
                before = await q.asked();
                await q.press();
                holds((await q.asked()) - before, 0, "how often a press on Continue, held, had the plugin asked");
                // THE MOMENT is the library's figure, to the millisecond.
                await q.passes(q.MS - 1);
                holds(await q.held(), HELD, `Continue ${q.MS - 1} ms after the question was drawn`);
                await q.passes(1);
                holds(await q.held(), LIVE, `Continue ${q.MS} ms after the question was drawn`);
                // Home makes the frame taller.
                await q.tall(WINDOW);
                holds(await q.held(), HELD, "Continue once Home has made the frame taller");
                before = await q.asked();
                await q.press();
                holds((await q.asked()) - before, 0, "how often a press on Continue had the plugin asked right after the frame grew");
                await q.passes(q.MS);
                holds(await q.held(), LIVE, "Continue once it has stood for the moment in the taller frame");
                // A press the plugin refuses, its answer kept back for a while: meanwhile Continue takes no other.
                const answered = keep();
                before = await q.asked();
                await q.press();
                holds([(await q.asked()) - before, await q.held()], [1, HELD], "how often that press had the plugin asked, and Continue while it is being handed on");
                // The answer comes: the page's own line comes above Continue, and moves it. HOW CONTINUE IS LEFT IN
                // THAT SAME TURN OF THE PAGE is noted in the page, as the line is shown: a button made live there
                // would be held again a drawn frame later, when the library hears of the page's new size, and a
                // press can come in between.
                await q.page.evaluate(() => {
                    const [line, button] = [document.querySelector(".uv-said"), document.querySelector("button[data-act=continue]")];
                    window.__asTheLineCame = null;
                    new MutationObserver((_, watch) => !line.hidden && (watch.disconnect(), (window.__asTheLineCame = [button.disabled, getComputedStyle(button).opacity]))).observe(line, { attributes: true, attributeFilter: ["hidden"] });
                });
                answered();
                await q.ask.locator(".uv-said.bad").waitFor();
                holds(await q.page.evaluate(() => window.__asTheLineCame), HELD, "Continue as the page's own line came above it (the plugin has answered: nothing is on its way)");
                await q.passes(q.MS);
                holds(await q.held(), LIVE, "Continue once it has stood for the moment under that line");
                // The press that hands on, where the button is drawn.
                model.askFails = "";
                await q.press();
                holds(await q.handedBack(), { title: "Strike leaflets for Saturday", voteYes: false }, "what the page handed back");
                // After it has handed on, a change of the frame's height has the page arm nothing.
                await q.page.evaluate(() => void (window.__armed.length = 0));
                await q.tall(WINDOW - TALLER);
                holds(await q.page.evaluate(() => window.__armed), [], "the timers the page armed when the frame's height changed after it had handed on (ms)");
            }),
        );

        await step(`${look}: asked of a member ${kind} in a frame too short to show Continue, the scroll that brings Continue into view holds it for the moment; a press in the same instant as a scroll hands nothing on and leaves Continue held; and Enter in the title field hands on once Continue has stood`, () =>
            asMember(async (put, holds) => {
                const q = await put(SHORT);
                if (await q.inView()) throw new Error(`the walk's play is off: a frame ${SHORT} px high shows Continue`);
                await q.passes(q.MS);
                holds(await q.held(), LIVE, "Continue once it has stood for the moment, below what the frame shows");
                // The person scrolls down to it.
                await q.scrolled(true);
                holds(await q.held(), HELD, "Continue once the page was scrolled down to it");
                let before = await q.asked();
                await q.press();
                holds((await q.asked()) - before, 0, "how often a press on Continue had the plugin asked right after the scroll");
                await q.passes(q.MS);
                holds(await q.held(), LIVE, "Continue once it has stood for the moment where the scroll left it");
                // THE SAME INSTANT: the page is scrolled and Continue is pressed before the page has been told of the scroll.
                before = await q.asked();
                const left = await q.button.evaluate((b) => (scrollBy({ top: -40, behavior: "instant" }), b.click(), [b.disabled, getComputedStyle(b).opacity]));
                holds((await q.asked()) - before, 0, "how often a press in the same instant as a scroll had the plugin asked");
                holds(left, HELD, "Continue as that press left it");
                // Enter in the title field. (The field is above what the frame shows: typing in it scrolls the page, which is a move.)
                await q.ask.locator("#title").fill("Hire the hall for June");
                await q.passes(q.MS);
                await q.ask.locator("#title").press("Enter");
                holds(await q.handedBack(), { title: "Hire the hall for June", voteYes: true }, "what Enter in the title field handed back once Continue had stood for the moment");
            }),
        );
    }

    // A MEMBER WHOSE NAME DOES NOT FIT ITS NUMBER (gofractally/psibase#2718). It signs in as `tkbznonku`; the record
    // names it `#lahl5g6q6hxia`; the client plugin's answer, worded by the host, names it `tkbznonku` again and says
    // the record's text beside it. The pages compare no name with the record: which row is the reader's, the votes it
    // votes with, what it voted and whether a motion is its own are the client plugin's words, and an account of the
    // plugin's is found in the record by the text of its number. Each step below is one place a page shows or relates
    // them; a member whose name reads back (dave) is walked through the same places, and another account whose name is
    // hashed, not a member, is shown nothing as its own. All of it twice: with the plugin's answer worded by NAMES (as
    // the node's host words it), and by the record's texts; `shown` is an account as a page then shows it.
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
            is(sent.slice(before).filter((s) => !["describe", "seats"].includes(s.method)), [{ method: "vote", params: [theirs.id, true], user: HASHED }], "what was sent");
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
                await v.tab.goto(`${HOME}/`);
                await v.tab.evaluate((p) => window.show(p), parent);
                const ask = v.tab.frameLocator("#ask");
                await ask.locator("form.uv-body").waitFor();
                return [await ask.locator(".uv-check").innerText(), await ask.locator(".uv-fee").innerText()];
            };
            // (Home says the member by its name; the record the page reads says `#…`.)
            for (const [parent, votes] of [[HASHED, 6], ["dave", 20]]) is(await asked(parent), [`Vote yes with ${parent}'s ${votes} votes as the motion opens`, `Members vote by votes held. ${parent} holds ${votes} of 60 votes; a motion passes at 31.`], `what ${parent} is told`);
            for (const parent of [OTHER, "mallory"]) is(await asked(parent), [`Vote yes for ${parent} as the motion opens`, `${parent} is not a member of tradeunion: only a member opens a motion.`], `what ${parent}, not a member, is told`);
        });

        await step(`${under}: a union whose name is hashed is listed as the client plugin names it and opened by that; the start page and its own page read again when the record's text of it is said to have changed; and a motion's way back, by the record's text, leads to it`, async () => {
            const name = union.account;
            const dave = union.members.find((x) => x.account === "dave");
            const erin = union.members.find((x) => x.account === "erin");
            const chip = () => v.page.locator(".uv-item[data-union] .uv-chip").allInnerTexts();
            // (The union is now the account `mhcfhrdpw`, which the record names by the text of its number.)
            union.account = written(OTHER);
            const moved = open("dave", "Move the office", [], 600);
            try {
                await go(v, "dave", "");
                is(await v.page.locator(".uv-item[data-union]").evaluateAll((items) => items.map((i) => i.dataset.union)), [shown(OTHER)], "the union in the list, as the client plugin names it");
                // The start page reads again when an event names that union, by the text of its number; and not
                // for another account whose name is hashed.
                is(await chip(), ["20 votes"], "dave's votes there before");
                try {
                    dave.votes = 21;
                    chain.block++;
                    await v.page.evaluate(([account, block]) => window.__tell("roles_members_changed", { account }, block), [written(OTHER), chain.block]);
                    await v.page.waitForFunction(() => document.querySelector(".uv-item[data-union] .uv-chip")?.textContent === "21 votes", null, { timeout: 5000 }).catch(() => {
                        throw new Error("the start page still says 20 votes: it did not read again when the union's members were said to have changed");
                    });
                    dave.votes = 22;
                    await v.page.evaluate(([account, block]) => window.__tell("roles_members_changed", { account }, block), [written(HASHED), chain.block]);
                    await v.page.waitForTimeout(500);
                    is(await chip(), ["21 votes"], "dave's votes after another account's change (the start page was not read again)");
                } finally {
                    dave.votes = 20;
                }
                await go(v, "dave", "");
                await v.page.locator(`.uv-item[data-union="${shown(OTHER)}"]`).click();
                await v.page.waitForSelector(`.uv-body[data-union="${written(OTHER)}"]`, { timeout: 5000 }).catch(() => {
                    throw new Error(`the list's way to the union led to ${v.page.url()}, which does not show it`);
                });
                is(new URL(v.page.url()).searchParams.get("union"), shown(OTHER), "the address the list led to");
                is(await mineOn(), ["dave"], "dave's row there");
                // A motion names its union as the record does: its way back has `#` in it.
                await go(v, "dave", `?motion=${moved.id}`);
                await v.page.locator("a.uv-back").click();
                await v.page.waitForSelector(`.uv-body[data-union="${written(OTHER)}"]`, { timeout: 5000 }).catch(() => {
                    throw new Error(`the motion's way back to its union led to ${v.page.url()}, which does not show it`);
                });
                is(new URL(v.page.url()).searchParams.get("union"), written(OTHER), "the address the motion's way back led to");
                is(await mineOn(), ["dave"], "dave's row there");
                await go(v, "erin", `?union=${OTHER}`);
                is(await v.page.locator(".uv-top h1").innerText(), written(OTHER), "the head, as the record writes the union");
                try {
                    erin.votes = 19;
                    chain.block++;
                    await v.page.evaluate(([account, block]) => window.__tell("roles_members_changed", { account }, block), [written(OTHER), chain.block]);
                    await v.page.waitForFunction(() => document.querySelector('.uv-row[data-member="erin"]')?.dataset.votes === "19", null, { timeout: 5000 }).catch(() => {
                        throw new Error("erin's row still says 16 votes: the page did not read again");
                    });
                } finally {
                    erin.votes = 16;
                }
            } finally {
                union.account = name;
                motions.splice(motions.indexOf(moved), 1);
            }
        });

        place.account = "franksons";
        model.words = "names";
    }

    await step(`${look}: nothing the pages asked for was outside the site, and no script failed`, async () => is(v.problems, [], "problems"));
    await v.close();
}
await browser.close();
console.log(failed ? `${failed} FAILED` : "all steps passed");
console.log(`pictures: ${SHOTS}`);
process.exit(failed ? 1 : 0);
