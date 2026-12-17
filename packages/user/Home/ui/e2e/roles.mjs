// roles.mjs <port> : ACTING AS A SHARED ACCOUNT, in real Home on a scratch chain, one person from sign-up to the end.
//
//   person > team (auth-multi, 1 of 2 with another account of the walk's) > union (union-vote, the team holds 20 of 25 votes)
//   hold: an auth-multi account whose member is the TEAM (the same auth service on two rungs)
//   other: an auth-multi account the person has NO role in
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"), with a picture of each stage in SHOTS:
//   a  as the person, one Save on the Profile page is ONE transaction of both actions
//   b  as the person, an auth service that is in no list of theirs is NOT framed
//   b1 as the person, AN ARRIVAL BY ADDRESS at their OWN auth service (in no list, and not in the store by design), on
//      a fresh load: its page is framed and told the person; the dock does not say it is not one of the apps here
//   c1 in the team: the same arrival, at the auth service of the rung below (the person's own), is framed too
//   c2 in the team, THE STACK CANNOT BE READ for a while (the walk fails every query to the team's auth service in
//      the browser; the node goes on): on a fresh load the team STAYS in the bar, no blocking notice comes, the dock
//      says "Can't confirm <team> just now", no app's page is told anybody and nothing is sent; when the queries
//      answer again the role is confirmed BY ITSELF, the notice goes and the app's page is told the team
//   c  in the team: a fresh load at the team's own auth service tells its page THE PERSON; an ordinary app THE TEAM
//   d  in the team: one Save is ONE ask and ONE proposal; the page says "Proposed for … — waiting for approval" calmly
//      and keeps the form; the console has no error line for it
//   e  two deep: the auth service of the rung BELOW (in no list) is framed and told the person
//   f  two deep: a Save unwinds union-vote's ask, then auth-multi's ask, then ONE proposal by the person
//   g  two deep: a LEGACY call from the union's own page is told the team, never the person; a legacy vote unwinds
//      from the team downward (auth-multi's ask only) into one proposal
//   h  a rung that cannot be entered (hold, through the team) leaves the person IN THE TEAM, in plain words
//   j0 A PAGE'S FIRST READ AFTER AN EVENT IS OF THE EVENT'S BLOCK OR AFTER: on the account's own page a handler of the
//      walk's reads once through the client plugin, once by fetch of /graphql and once through the plugin of the older
//      kind, when the walk's key lowers and raises the person's level; each first read is the new level
//   j  A REAL REMOVAL ON THE CHAIN, NOTHING PRESSED: the person is taken out of an account they act as (by a key that
//      is a member of it, from the command line) while its form is typed in on an app's page; the blocking notice
//      comes up BY ITSELF (the auth service's client plugin says the members changed, and the stack is confirmed again
//      at that event's block), no app stays framed and nothing is sent
//   i  a role the frame does not confirm at all is left with a BLOCKING notice; until OK no app is framed; on OK the
//      app in front is loaded afresh as the person
//   d, f, g also: where a layer's own page asked, the dock's own approval sheet does not ask as well
//   k  (ROLES_OWNED=1 only: a chain with owned accounts) an account the person owns, MADE AT THE DOCK'S OWN PAGE
//      "New account" (the menu's row, a name typed, one press: one transaction) and entered by its "Use <name>"; its
//      row says "Owned by you" and no level; a Save there brings up THE DOCK'S OWN SHEET, which lists every action the app asked for, in order,
//      before any key is used; Cancel uses no key and sends nothing; one Approve is one transaction of the owner's,
//      and the app is told it was SENT
//
// HOW IT IS RUN (a scratch chain with Home, Supervisor, CommonApi, Profiles, AuthMulti and union-vote installed;
// never somebody's demo). Like the other walks here, from a folder where `playwright-core` resolves,
// beside lib.mjs:
//   PSIBASE=<the psibase binary> PSIBASE_HOST=<root host> PSIBASE_SCHEME=https PLAYWRIGHT_CORE=<dir with playwright-core>
//   NODE_EXTRA_CA_CERTS=<the scratch CA> SHOTS=<folder for the pictures> ROLES_SOCKET=<the node's unix socket>
//   ROLES_BUILD=<tool set dir> ROLES_CHAIN=<chain dir> [ROLES_FUEL=<this tree>/tools/apps-demo/fuel.sh]
//   [WALK_BROWSER=webkit] [VIEW=1280x800 | 390x844]
//   [ROLES_FUEL_AMOUNT=<ten-thousandths of PSI given to each account made, default 10000 = 1 PSI: the least that was seen to do; the treasury is read first and the walk refuses to start where it is too low>]
//   node roles.mjs <port>
// It ends "all held" or "<n> failed".
//
// FAULTS IT IS KNOWN TO CATCH, each planted in the packages INSTALLED ON THE CHAIN and the walk run against them
// (2026-12-14; the line that failed is named):
//   Home, `roleWordFor` answers every app as ordinary (the team's own service told the team)   -> c
//   Home, `mayFrame` without the stack's auth services                                          -> e
//   Home, a stack that could not be read taken for a refusal (`isRefusal` always true)           -> c2
//   Home, the account's own auth service asked before it is known who is signed in, and "could not ask" kept as
//   "it has none" (the tree at e5629a8892, as installed)                                        -> b1
//   Home, `sendHold`/`leftRole` not holding (the role left with a passing note, frames kept)    -> i
//   Home, `confirmDown` dropping the whole role                                                 -> h
//   common-lib, the page's floor not raised by an event (client-plugin.ts `raiseReadFloor`)       -> j0 (fetch, older plugin), most runs
//   Home, the members event not listened to (`hearMembers`)                                     -> j
//   Home, the frame not told the event's block (`roleUse`): the level is read before the block is done -> j, most runs
//   (Home, a send in a role not confirmed again before it goes on: by its unit test only since j changed; a
//   removal on the chain is now heard before anything can be pressed.)
//   Supervisor, `legacySaid` letting get-current-user run                                       -> g
//   Supervisor, `callAnswer` answering a proposal as done                                       -> d
// (The exports an app may call in a role are walked apart: roles-x.mjs.)
import { execFileSync } from "node:child_process";
import { createPublicKey } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { HOME, person, signUpAtWww, rand, shots, T, browser, frameOf, root } from "./lib.mjs";
import { walkLimit } from "./walk-limit.mjs";
const need = (name) => process.env[name] || (console.error(`roles: ${name} is not set (see the top of this file)`), process.exit(2));
const A = ["-a", `http://${process.env.PSIBASE_HOST}/`, "--proxy", `unix:${need("ROLES_SOCKET")}`];
const FUEL = process.env.ROLES_FUEL || fileURLToPath(new URL("../../../../../tools/apps-demo/fuel.sh", import.meta.url));
const cli = (args, input) => execFileSync(process.env.PSIBASE, [...args, ...A], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
/**
 * THE TREASURY (the first producer's balance of the network's token, which every account this walk makes is given
 * fuel from): said at the start, and the walk does not start where it would not cover what the walk gives.
 */
const FUEL_EACH = process.env.ROLES_FUEL_AMOUNT || "10000";
const ACCOUNTS_MADE = 5;
{
    const token = Number(fs.readFileSync(path.join(need("ROLES_CHAIN"), "psi-token"), "utf8").trim());
    const trace = cli(["push", "--trace", "json", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "getBalance", data: { token_id: token, account: "prod" } }]));
    const found = /"retval":\s*\{\s*"value":\s*"?(\d+)"?/.exec(trace)?.[1];
    const has = found === undefined ? NaN : Number(found);
    const wants = ACCOUNTS_MADE * Number(FUEL_EACH);
    console.log(`treasury: ${Number.isNaN(has) ? "could not be read" : (has / 10000).toFixed(4) + " PSI"}; this walk gives ${ACCOUNTS_MADE} account(s) ${(Number(FUEL_EACH) / 10000).toFixed(4)} PSI of fuel each`);
    if (!(has >= wants)) {
        console.error(`roles: NOT STARTED: the treasury does not hold the ${(wants / 10000).toFixed(4)} PSI this walk gives its accounts. Give prod more of the token, or boot a new scratch chain.`);
        process.exit(2);
    }
}
const push = (actions) => cli(["push", "-"], JSON.stringify(actions));
const cli0 = (args) => execFileSync(process.env.PSIBASE, args, { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
const name = "rp" + rand();
const team = "team" + rand();
// (The other member of every account made here: an account of the walk's own, which sends nothing and is given no fuel.)
const mate = "mate" + rand();
const union = "uni" + rand();
const hold = "hold" + rand();
const other = "oth" + rand();
const gone = "gone" + rand();
// (ONE SIZE A RUN: VIEW=<width>x<height>, e.g. 1280x800 or 390x844; none: the library's own.)
const view = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const p = await person(view ? { width: Number(view[1]), height: Number(view[2]) } : undefined);
await signUpAtWww(p, name);
cli(["create", "-i", mate]);
for (const account of [team, union, hold, other, gone]) {
    cli(["create", "-i", account]);
    execFileSync("bash", [FUEL, need("ROLES_BUILD"), need("ROLES_CHAIN"), account, FUEL_EACH], { env: { ...process.env }, encoding: "utf8" });
}
const m = (a) => ({ account: a, key: null, level: 3, label: "" });
const record = (account, members) => [
    { sender: account, service: "auth-multi", method: "setRecord", data: { account, members: members.map(m), needed: 1, control: 1, public: false, lifetime: 604800 } },
    { sender: account, service: "accounts", method: "setAuthServ", data: { authService: "auth-multi" } },
];
// (The union, told to the registry while the team is still its own; and a motion that stays open, moved without the team's vote.)
push([
    { sender: union, service: "union-vote", method: "setUnion", data: { account: union, members: [{ account: team, votes: 20 }, { account: mate, votes: 5 }], period: 259200 } },
    { sender: union, service: "accounts", method: "setAuthServ", data: { authService: "union-vote" } },
]);
push([{ sender: team, service: "union-vote", method: "refresh", data: { account: union } }]);
push([{ sender: team, service: "union-vote", method: "propose", data: { account: union, title: "The walk's open motion", actions: [{ sender: union, service: "profiles", method: "setProfile", rawData: "" }], voteYes: false } }]);
push([...record(team, [name, mate]), ...record(hold, [team, mate]), ...record(other, [mate])]);
// (gone: the person, and A KEY of the walk's own, made now. A transaction of the account that carries that key's
// signature meets its control rule: that is how the walk takes the person out later, as another member would.)
fs.mkdirSync(shots, { recursive: true });
// (A file of its own each run: the command does not write over one that is there. A key of this walk's account `gone` only.)
const keyFile = path.join(shots, `roles-walk-key-${gone}.pem`);
cli0(["key", "generate", "--pem", "-o", keyFile]);
const spki = createPublicKey(execFileSync(process.env.PSIBASE, ["key", "show", keyFile], { encoding: "utf8" })).export({ type: "spki", format: "der" }).toString("hex");
const keyMember = { account: null, key: { service: "verify-k1", rawData: spki }, level: 3, label: "the walk's key" };
const goneRecord = (members) => ({ sender: gone, service: "auth-multi", method: "setRecord", data: { account: gone, members, needed: 1, control: 1, public: false, lifetime: 604800 } });
push([goneRecord([m(name), keyMember]), { sender: gone, service: "accounts", method: "setAuthServ", data: { authService: "auth-multi" } }]);
push([team, hold, other, gone].map((account) => ({ sender: "prod", service: "auth-multi", method: "refresh", data: { account } })));
console.log("signed up", name, "| team", team, "| union", union, "| hold", hold, "| other", other);

const { page } = p;
let failed = 0;
// (THE WALK ENDS: a limit on the whole of it and on each step, walk-limit.mjs. Each line said starts the next step's.)
const limit = walkLimit({ name: "roles", page, log: p.log, failed: () => failed });
const say = (ok, words) => (ok || failed++, limit.said(words), console.log(ok ? "ok  " : "FAIL", words));
const shot = (step) => page.screenshot({ path: path.join(shots, `roles-${step}.png`) });
const rolePath = () => page.evaluate(() => window.__home.role?.path ?? null);
const within = (promise, ms, otherwise) => Promise.race([promise, new Promise((r) => setTimeout(() => r(otherwise), ms))]);
/** Who the page of `frame` is told is signed in (common-lib's own answer). */
const toldTo = (frame) => (frame ? within(frame.evaluate(async () => (await import("/common/common-lib.js")).account.ready), 30000, "(no answer in 30 s)") : "(no frame)");
/** A fresh load of Home at `app`, and its frame where the dock made one. */
const loadAt = async (app, wait = 60) => {
    await page.goto(`${HOME}/@${app}/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    let frame;
    for (let i = 0; i < wait && !(frame = frameOf(page, app)); i++) await page.waitForTimeout(500);
    return frame;
};
/** The transactions the supervisor's frame published since log line `from`: each one's actions as "service::method". */
const published = (from) => {
    const out = [];
    const seen = new Set();
    p.log.forEach((l, i) => {
        if (i < from || !/Publishing transaction/.test(l)) return;
        // (A line may be heard twice by the walk; a transaction is one sequence number.)
        const sequence = /sequence (\d+) of/.exec(l)?.[1] ?? `line ${i}`;
        if (seen.has(sequence)) return;
        seen.add(sequence);
        const text = p.log.slice(i, i + 60).join(" ");
        const end = text.indexOf("Transaction applied");
        const part = end < 0 ? text : text.slice(0, end);
        const actions = part.slice(0, part.indexOf('"claims"') < 0 ? undefined : part.indexOf('"claims"'));
        out.push([...actions.matchAll(/"service": "([^"]+)",?\s*(?:\[console\.log\])?\s*"method": "([^"]+)"/g)].map((x) => `${x[1]}::${x[2]}`));
    });
    return out;
};
/** The Profile page's form, ready to type in (a new account's welcome page is left by its "Not now"). */
const profileForm = async () => {
    let f = await loadAt("profiles", 120);
    const ready = async () => {
        for (let i = 0; i < 120; i++) {
            f = frameOf(page, "profiles");
            if (f && (/welcome/.test(f.url()) || (await f.locator("#display-name:not([disabled])").count().catch(() => 0)))) return;
            await page.waitForTimeout(500);
        }
    };
    await ready();
    if (f && /welcome/.test(f.url())) {
        await f.getByText("Not now").click();
        await page.waitForTimeout(3000);
        f = await loadAt("profiles", 120);
        await ready();
    }
    return f;
};
/** The account menu, by the caret at the button's right edge (its middle is a crumb of the path once a role is in use). */
const menu = async () => {
    const box = await page.locator("#me").boundingBox();
    await page.locator("#me").click({ position: { x: box.width - 8, y: box.height / 2 } });
};
/**
 * The Profile form with `value` typed as the name and Save pressed. (Seen once, after many fresh loads in one tab: the
 * headless browser could not give the page's plugin its memory, "WebAssembly.instantiate(): Out of memory", and Save
 * stayed off. The page is then loaded again, twice at most; it is said when that happened.)
 */
const typeAndSave = async (value) => {
    let f;
    for (let attempt = 0; attempt < 3; attempt++) {
        f = await profileForm();
        await page.waitForTimeout(3000);
        await f.fill("#display-name", value);
        if (await f.locator("#save:not([disabled])").waitFor({ timeout: 10000 }).then(() => true, () => false)) break;
        console.log(`(the Profile page's Save stayed off; loaded again. Out of memory lines: ${p.log.filter((l) => /Out of memory/.test(l)).length})`);
    }
    const from = p.log.length;
    const before = p.log.filter((l) => /Transaction applied/.test(l)).length;
    await f.click("#save");
    return { f, from, before };
};
const enter = async (account, depth) => {
    await menu();
    await page.locator(`[data-role-enter="${account}"]`).click({ timeout: 20000 });
    await page.waitForFunction((d) => window.__home.role?.path?.length === d, depth, { timeout: T });
};
const strip = () => page.evaluate(() => [...document.querySelectorAll("#ask-strip li")].map((li) => `${li.textContent}:${li.dataset.state}`).join(" > "));
/** The ask page of `service` in the dock's window. */
const layer = async (service) => {
    let lf;
    for (let i = 0; i < 120 && !(lf = page.frames().find((x) => x.url().startsWith(`https://${service}.${root}/`) && x.parentFrame() === page.mainFrame() && /ask\.html/.test(x.url()))); i++) await page.waitForTimeout(500);
    if (!lf) throw new Error(`no ask page of ${service} came up; strip: ${await strip()}`);
    return lf;
};
/**
 * THE DOCK'S OWN APPROVAL SHEET (a send in a role in which no layer's page showed: Home roles-core.ts `mustApprove`):
 * what it lists, as a person reads it; null: it is not up.
 */
const sheet = () =>
    page.evaluate(() => {
        const approve = document.getElementById("ask-role-approve");
        if (!approve || !approve.checkVisibility()) return null;
        return { title: document.getElementById("ask-app")?.textContent ?? "", lines: [...document.querySelectorAll("#ask-approve-list .what")].map((x) => x.textContent ?? ""), open: document.querySelectorAll("#ask-approve-list details[open]").length, cancel: document.getElementById("ask-role-close")?.textContent ?? "" };
    });
/** How many times the walk pressed the sheet's "Approve". */
let approvals = 0;
/** The window is over: closed, or it says the send was not sent. What it says where it was not. (The dock's own sheet, where it comes up, is approved by its visible button, once.) */
const asked = async () => {
    const over = () => page.evaluate(() => !document.getElementById("ask-strip") || document.getElementById("ask-role")?.dataset.outcome === "refused");
    let pressed = false;
    for (const until = Date.now() + 90000; Date.now() < until && !(await over()); await page.waitForTimeout(250)) {
        if (pressed || !(await sheet())) continue;
        await shot(`sheet-${approvals + 1}`);
        await page.locator("#ask-role-approve").click({ timeout: 5000 });
        pressed = true;
        approvals++;
    }
    await page.waitForFunction(() => !document.getElementById("ask-strip") || document.getElementById("ask-role")?.dataset.outcome === "refused", null, { timeout: 1000 });
    return page.evaluate(() => (document.getElementById("ask-role")?.dataset.outcome === "refused" ? document.getElementById("ask-app")?.textContent : null));
};
const errorsAboutProposed = () => p.log.filter((l) => /console\.error.*(Call to .* failed|proposed: )/.test(l)).length;

try {
    // a. AS THE PERSON: one Save is one transaction of both actions (the provider box offers this node).
    let { f, from } = await typeAndSave("Person " + name);
    await f.locator("#save-status", { hasText: /Saved|Not saved/ }).waitFor({ timeout: 60000 });
    await page.waitForTimeout(3000);
    const mine = published(from).filter((t) => t.some((a) => a.startsWith("profiles::")));
    say(mine.length === 1 && mine[0].slice(0, 2).join() === "profiles::setprofile,profiles::setprovider", `a. AS THE PERSON, ONE SAVE IS ONE TRANSACTION OF BOTH ACTIONS: ${JSON.stringify(mine)}; the page: ${await f.locator("#save-status").innerText()}`);
    await shot("a-person-saved");

    // b. AS THE PERSON: auth-multi is not their auth service and they have not added it.
    await loadAt("auth-multi", 12);
    let at = await page.evaluate(() => ({ active: window.__home.active ?? null, frames: window.__home.frames }));
    say(!at.frames.includes("auth-multi") && !frameOf(page, "auth-multi"), `b. AS THE PERSON, AN AUTH SERVICE IN NO LIST OF THEIRS IS NOT FRAMED: ${JSON.stringify(at)}`);

    // b1. AS THE PERSON, AN ARRIVAL BY ADDRESS AT THEIR OWN AUTH SERVICE (whichever the accounts service says it is).
    const ownService = await page.evaluate(async (who) => (await (await fetch("/proxy/accounts/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ getAccount(accountName: "${who}") { authService } }` })).json()).data?.getAccount?.authService ?? null, name);
    /** A fresh load of Home at `/@<service>/#/security`: what the dock made of it within 20 s. */
    const arriveAt = async (service) => {
        await page.goto("about:blank");
        await page.goto(`${HOME}/@${service}/#/security`);
        await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
        let frame;
        for (let i = 0; i < 40 && !(frame = frameOf(page, service)); i++) await page.waitForTimeout(500);
        const dock = await page.evaluate(() => ({ active: window.__home.active ?? null, frames: window.__home.frames, stray: window.__home.stray ?? null, line: document.getElementById("stray")?.textContent ?? null }));
        return { frame, dock };
    };
    let arrived = await arriveAt(ownService);
    const arrivedTold = await toldTo(arrived.frame);
    say(!!ownService && !!arrived.frame && arrived.dock.active === ownService && arrived.dock.stray === null && arrivedTold === name, `b1. AS THE PERSON, AN ARRIVAL BY ADDRESS AT THEIR OWN AUTH SERVICE (${ownService}) IS FRAMED and told ${arrivedTold}: ${JSON.stringify(arrived.dock)}`);
    await shot("b1-arrived-own-service");

    // c. IN THE TEAM, fresh loads.
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    await enter(team, 2);
    await shot("c-entered-team");
    // c1. THE SAME ARRIVAL IN THE TEAM, at the auth service of the rung below (the person's own).
    arrived = await arriveAt(ownService);
    say(!!arrived.frame && arrived.dock.active === ownService && arrived.dock.stray === null && (await rolePath())?.length === 2, `c1. IN THE TEAM, AN ARRIVAL BY ADDRESS AT THE PERSON'S OWN AUTH SERVICE (${ownService}) IS FRAMED: ${JSON.stringify(arrived.dock)}; role: ${JSON.stringify(await rolePath())}`);
    // c2. THE STACK CANNOT BE READ: every query to the team's own auth service fails in the browser (the node is up).
    const unread = (route) => (route.request().method() === "POST" ? (limit.intercepts(route.request()), route.abort("failed")) : route.continue());
    await page.context().route(`https://auth-multi.${root}/**`, unread);
    const before2 = p.log.filter((l) => /Publishing transaction/.test(l)).length;
    await page.goto("about:blank");
    await page.goto(`${HOME}/@profiles/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    const said2 = await page.waitForFunction(() => document.querySelector("#role-note span")?.textContent ?? "", null, { timeout: 40000 }).then((h) => h.jsonValue(), () => "(no notice in 40 s)");
    const pf2 = frameOf(page, "profiles");
    const told2 = pf2 ? await within(pf2.evaluate(async () => (await import("/common/common-lib.js")).account.ready), 4000, "(nobody yet)") : "(no frame)";
    const held2 = { role: await rolePath(), left: await page.locator("#role-left").count(), bar: (await page.locator("#me").innerText()).replace(/\s+/g, " ").trim(), sent: p.log.filter((l) => /Publishing transaction/.test(l)).length - before2 };
    await shot("c2-cant-confirm");
    say(said2 === `Can't confirm ${team} just now` && held2.role?.length === 2 && held2.role[1] === team && held2.left === 0 && held2.bar.includes(team) && told2 !== name && told2 !== team && held2.sent === 0, `c2. THE STACK CANNOT BE READ: THE TEAM STAYS, NOTHING IS LEFT OR SENT, AND THE DOCK SAYS "${said2}": ${JSON.stringify(held2)}; the app's page is told ${told2}`);
    await page.context().unroute(`https://auth-multi.${root}/**`, unread);
    // (Asked again by the dock itself, after its wait: at most some tens of seconds. Nothing is pressed.)
    const again2 = await page.waitForFunction(() => !document.getElementById("role-note"), null, { timeout: 90000 }).then(() => true, () => false);
    let pf3;
    for (let i = 0; i < 60 && !(pf3 = frameOf(page, "profiles")); i++) await page.waitForTimeout(500);
    const told3 = await toldTo(pf3);
    say(again2 && told3 === team && (await rolePath())?.length === 2 && (await page.locator("#role-left").count()) === 0, `c2. WHEN IT CAN BE READ AGAIN THE ROLE IS CONFIRMED BY ITSELF: the notice gone: ${again2}; the app's page is told ${told3} (the team, ${team}); role: ${JSON.stringify(await rolePath())}`);
    const ownTold = await toldTo(await loadAt("auth-multi"));
    say(ownTold === name, `c. IN THE TEAM, A FRESH LOAD AT ITS OWN AUTH SERVICE tells the page ${ownTold} (the person, ${name}); role: ${JSON.stringify(await rolePath())}`);
    const appTold = await toldTo(await loadAt("profiles"));
    say(appTold === team, `c. IN THE TEAM, A FRESH LOAD AT AN ORDINARY APP tells the page ${appTold} (the team, ${team})`);

    // d. IN THE TEAM: one Save, one ask, one proposal, said calmly.
    const applied = () => p.log.filter((l) => /Transaction applied/.test(l)).length;
    let before;
    ({ f, from, before } = await typeAndSave("Team " + team));
    await page.waitForSelector("#ask-strip", { timeout: 30000 });
    say(applied() === before, "d. NOTHING WENT OUT before the question");
    let lf = await layer("auth-multi");
    await lf.waitForSelector('[data-do="continue"]', { timeout: 30000 });
    const text = (await lf.locator("body").innerText()).replace(/\s+/g, " ");
    await shot("d-team-ask");
    await lf.fill("#reason", "One save").catch(() => undefined);
    await lf.click('[data-do="continue"]');
    let refused = await asked();
    await page.waitForTimeout(8000);
    let sent = published(from);
    say(!refused && (await page.locator("#ask-strip").count()) === 0 && sent.length === 1 && sent[0].join() === "auth-multi::propose" && /setProfile/i.test(text) && /setProvider/i.test(text), `d. IN THE TEAM, ONE SAVE IS ONE ASK (showing both actions) AND ONE PROPOSAL: not sent: ${refused}; published ${JSON.stringify(sent)}`);
    let status = await f.locator("#save-status").innerText().catch(() => "?");
    let calm = !((await f.locator("#save-status").getAttribute("class").catch(() => "bad")) ?? "").includes("bad");
    say(status === `Proposed for ${team} — waiting for approval` && calm && (await f.inputValue("#display-name")) === "Team " + team, `d. THE PAGE SAYS IT CALMLY AND KEEPS THE FORM: "${status}" (calm: ${calm}); as typed: ${await f.inputValue("#display-name")}`);
    say(errorsAboutProposed() === 0, `d. THE CONSOLE HAS NO ERROR LINE FOR THE PROPOSAL: ${errorsAboutProposed()}`);
    say(approvals === 0, `d. THE TEAM'S OWN PAGE WAS THE ASKING: the dock's own sheet did not ask a second time (its Approve pressed ${approvals} time(s))`);
    await shot("d-team-proposed");
    await page.locator('[data-do="role-note-close"]').click({ timeout: 2000 }).catch(() => undefined);

    // e. TWO DEEP: the union in use (its service: union-vote); auth-multi is the service of the rung below.
    await enter(union, 3);
    await shot("e-entered-union");
    const below = await loadAt("auth-multi");
    at = await page.evaluate(() => ({ active: window.__home.active ?? null, frames: window.__home.frames, role: window.__home.role?.path ?? null }));
    const belowTold = await toldTo(below);
    say(!!below && at.active === "auth-multi" && at.role?.length === 3 && belowTold === name, `e. TWO DEEP, THE AUTH SERVICE OF THE RUNG BELOW (in no list) IS FRAMED and told ${belowTold} (the person): ${JSON.stringify(at)}`);

    // f. TWO DEEP: a Save unwinds through both services.
    ({ f, from, before } = await typeAndSave("Union " + union));
    await page.waitForSelector("#ask-strip", { timeout: 30000 });
    const uf = await layer("union-vote");
    await uf.waitForSelector('[data-act="continue"]', { timeout: 30000 });
    const strip1 = await strip();
    await shot("f-union-ask");
    // (Moved without the team's yes: the motion stays open.)
    const yes = uf.locator("label.uv-check input");
    if (await yes.isChecked().catch(() => false)) await yes.uncheck();
    await uf.click('[data-act="continue"]');
    lf = await layer("auth-multi");
    await lf.waitForSelector('[data-do="continue"]', { timeout: 30000 });
    const strip2 = await strip();
    await shot("f-team-ask");
    await lf.fill("#reason", "The union's profile").catch(() => undefined);
    await lf.click('[data-do="continue"]');
    refused = await asked();
    await page.waitForTimeout(8000);
    sent = published(from);
    say(!refused && sent.length === 1 && sent[0].join() === "auth-multi::propose" && (await rolePath())?.length === 3, `f. TWO DEEP, A SAVE UNWINDS union-vote THEN auth-multi INTO ONE PROPOSAL: strips "${strip1}" then "${strip2}"; not sent: ${refused}; published ${JSON.stringify(sent)}`);
    status = await f.locator("#save-status").innerText().catch(() => "?");
    say(status === `Proposed for ${union} — waiting for approval`, `f. the page: "${status}"`);
    say(approvals === 0, `f. two layers' own pages were the asking: the dock's own sheet did not ask as well (its Approve pressed ${approvals} time(s))`);
    await shot("f-union-proposed");
    await page.locator('[data-do="role-note-close"]').click({ timeout: 2000 }).catch(() => undefined);

    // g. TWO DEEP: the union's own page, a legacy page. It is the union's own service: told the rung below, the team.
    let af = await loadAt("union-vote");
    await page.waitForTimeout(8000);
    af = frameOf(page, "union-vote");
    const legacyUser = await within(af.evaluate(async () => { try { return await (await import("/common/common-lib.js")).getSupervisor().functionCall({ service: "host", plugin: "accounts", intf: "api", method: "getCurrentUser", params: [] }); } catch (e) { return "FAILED: " + (e?.message ?? e); } }), 40000, "(no answer in 40 s)");
    say(legacyUser === team, `g. A LEGACY CALL from the union's own page is told ${JSON.stringify(legacyUser)} is signed in (the team, ${team}; never ${name})`);
    const motion = await af.locator('a.uv-item[data-state="open"]').first().getAttribute("data-motion");
    await af.locator(`a.uv-item[data-motion="${motion}"]`).first().click({ timeout: 15000 });
    await page.waitForTimeout(6000);
    af = frameOf(page, "union-vote");
    from = p.log.length;
    before = applied();
    await af.locator('[data-act="vote-yes"]').click({ timeout: 15000 });
    await page.waitForSelector("#ask-strip", { timeout: 30000 });
    const early = applied() - before;
    const vf = await layer("auth-multi");
    await vf.waitForSelector('[data-do="continue"]', { timeout: 30000 });
    const unionAsk = page.frames().some((x) => x.url().startsWith(`https://union-vote.${root}/ask.html`));
    await shot("g-vote-ask");
    await vf.fill("#reason", "The team votes yes").catch(() => undefined);
    await vf.click('[data-do="continue"]');
    refused = await asked();
    await page.waitForTimeout(8000);
    sent = published(from);
    // (The legacy plugin logs the vote's own transaction as it builds it; the frame stops it before it is signed or
    // pushed. What counts is what was APPLIED: one transaction, the person's proposal.)
    const went = applied() - before;
    say(early === 0 && !unionAsk && !refused && went === 1 && sent.length > 0 && sent[sent.length - 1].join() === "auth-multi::propose", `g. A LEGACY VOTE UNWINDS FROM THE TEAM DOWNWARD into one proposal: out before the question: ${early}; the union's own ask up: ${unionAsk}; not sent: ${refused}; applied since the press: ${went}; built ${JSON.stringify(sent)}`);
    say(errorsAboutProposed() === 0, `g. the console has no error line for the proposals: ${errorsAboutProposed()}`);
    say(approvals === 0, `g. the dock's own sheet did not ask as well (its Approve pressed ${approvals} time(s))`);
    await shot("g-vote-proposed");
    await page.locator('[data-do="role-note-close"]').click({ timeout: 2000 }).catch(() => undefined);

    // h. A RUNG THAT CANNOT BE ENTERED: hold, through the team (its service answers only its direct members, and
    // the question bears the person). The person stays in the team, and is told in plain words.
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account && window.__home.role?.path?.length === 3, null, { timeout: T });
    await menu();
    await page.locator(`[data-role-return="${team}"]`).first().click({ timeout: 20000 });
    await page.waitForFunction(() => window.__home.role?.path?.length === 2, null, { timeout: T });
    await page.waitForTimeout(3000);
    await menu();
    const offered = await page.locator(`[data-role-enter="${hold}"]`).count();
    if (!offered) say(false, `h. the team's menu does not offer ${hold}: ${(await page.locator("#panel-me, .panel.open").first().innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
    else {
        await page.locator(`[data-role-enter="${hold}"]`).click({ timeout: 20000 });
        await page.waitForFunction(() => document.getElementById("role-note") || document.getElementById("role-left") || window.__home.role?.path?.length === 3, null, { timeout: T });
        await page.waitForTimeout(4000);
        const now = await rolePath();
        const note = (await page.locator("#role-note span").first().innerText().catch(() => "")).trim();
        const blocked = await page.locator("#role-left").count();
        await shot("h-not-entered");
        // (What the dock said of it in its console, and what the node answered worse than 200 meanwhile.)
        const dockSaid = p.log.filter((l) => /dock: .*(not confirmed|could not be confirmed)/.test(l)).slice(-2).join(" | ");
        // (A stack that merely could not be read is not "entered": the dock's notice says so, and nothing is confirmed.)
        if (/^Can't confirm /.test(note)) say(false, `h. THE RUNG WAS NEITHER ENTERED NOR REFUSED: "${note}"; role ${JSON.stringify(now)}; the dock: ${dockSaid}; ${p.log.filter((l) => /^\[http /.test(l)).slice(-4).join(" | ")}`);
        else if (now?.length === 3) say(now[2] === hold, `h. ${hold} WAS ENTERED through the team on this chain: ${JSON.stringify(now)} (the node confirms it; nothing to say)`);
        else say(now?.length === 2 && now[1] === team && blocked === 0 && /^.+ could not be entered through .+ yet$/.test(note) && note.includes(hold), `h. A RUNG THAT CANNOT BE ENTERED LEAVES THE PERSON IN THE TEAM, IN PLAIN WORDS: role ${JSON.stringify(now)}; the note: "${note}"; the blocking notice up: ${blocked}`);
        await page.locator('[data-do="role-note-close"]').click({ timeout: 2000 }).catch(() => undefined);
    }

    // j. A REAL REMOVAL. The person enters `gone`, types in its Profile form; the walk's key (a member) then takes
    // the person out of the account ON THE CHAIN. NOTHING IS PRESSED: the notice must come by itself.
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    if ((await rolePath())?.length) {
        await menu();
        await page.locator(`[data-role-return="${name}"]`).first().click({ timeout: 20000 });
        await page.waitForFunction(() => !window.__home.role, null, { timeout: T });
        await page.waitForTimeout(2000);
    }
    await enter(gone, 2);

    // j0. A PAGE THAT READS AGAIN BECAUSE OF AN EVENT GETS THE NEW STATE ON ITS FIRST READ. The account's own page (its
    // auth service's) is open; a handler of the walk's, put on the page's own client plugin, reads ONCE in each of the
    // three ways a page reads (its client plugin; a fetch of the service's /graphql; a call into the plugin of the
    // older kind), with no loop and no timer. The walk's key changes the person's level in the account, twice.
    await menu();
    await page.locator('[data-do="role-page"]').first().click({ timeout: 20000 });
    let mf;
    for (let i = 0; i < 60 && !(mf = frameOf(page, "auth-multi")); i++) await page.waitForTimeout(500);
    await page.waitForTimeout(6000);
    mf = frameOf(page, "auth-multi");
    const floorAsked = [];
    const onRequest = (r) => { if (/\/\/auth-multi\.[^/]*\/graphql$/.test(r.url()) && r.frame() === mf) floorAsked.push(r.headers()["psibase-at-least-block"] ?? null); };
    page.on("request", onRequest);
    await mf.evaluate(async ([account, person]) => {
        const lib = await import("/common/common-lib.js");
        window.__heard = [];
        lib.clientPlugin().on("roles_members_changed", async (args, of) => {
            if (args?.account !== account) return;
            const got = { block: of?.block ?? null };
            window.__heard.push(got);
            const viaPlugin = lib.clientPlugin().call("record", { account }).then((r) => r?.your_level ?? r?.yourLevel ?? null, (e) => `failed: ${e?.message ?? e}`);
            const viaFetch = fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ record(account:"${account}") { changes } }` }).then((r) => ({ status: r.status, stamp: Number(r.headers.get("Psibase-Block") ?? 0) }), (e) => ({ failed: String(e) }));
            const viaOlder = lib.getSupervisor().functionCall({ service: "auth-multi", plugin: "plugin", intf: "roles-hook-auth", method: "level", params: [account, person] }).then((l) => l, (e) => `failed: ${e?.message ?? e}`);
            // (Each is written down as it comes, so that one that does not come is seen to be the one.)
            await Promise.all([viaPlugin.then((v) => (got.plugin = v)), viaFetch.then((v) => (got.fetch = v)), viaOlder.then((v) => (got.older = v))]);
            got.done = true;
        });
    }, [gone, name]);
    const heardAfter = async (level, count) => {
        cli(["push", "-s", keyFile, "-"], JSON.stringify([goneRecord([{ ...m(name), level }, keyMember])]));
        await mf.waitForFunction((n) => window.__heard?.length >= n && window.__heard[n - 1].done, count, { timeout: 30000 }).catch(() => undefined);
        return mf.evaluate((n) => window.__heard?.[n - 1] ?? null, count);
    };
    const lowered = await heardAfter(2, 1);
    const raised = await heardAfter(3, 2);
    page.off("request", onRequest);
    const firstRead = (got, word) => !!got && got.block > 0 && got.plugin === word && got.older === word && got.fetch?.stamp >= got.block;
    say(firstRead(lowered, "propose") && firstRead(raised, "approve") && raised.block > lowered.block,
        `j0. A PAGE'S FIRST READ AFTER THE EVENT IS OF THE EVENT'S BLOCK OR AFTER, three ways (client plugin; fetch; older plugin): level lowered ${JSON.stringify(lowered)}; raised again ${JSON.stringify(raised)}`);
    say(floorAsked.length === 2 && floorAsked[0] === String(lowered?.block) && floorAsked[1] === String(raised?.block), `j0. the page's own fetch said the event's block to the node: ${JSON.stringify(floorAsked)}`);
    say((await rolePath())?.length === 2 && !(await page.locator("#role-left").count()), `j0. the role is kept through both (the person stayed a member): ${JSON.stringify(await rolePath())}`);
    await shot("j0-first-read");

    let gf;
    for (let attempt = 0; attempt < 3; attempt++) {
        gf = await profileForm();
        await page.waitForTimeout(3000);
        await gf.fill("#display-name", "Gone " + gone);
        if (await gf.locator("#save:not([disabled])").waitFor({ timeout: 10000 }).then(() => true, () => false)) break;
    }
    from = p.log.length;
    const appliedBefore = p.log.filter((l) => /Transaction applied/.test(l)).length;
    cli(["push", "-s", keyFile, "-"], JSON.stringify([goneRecord([keyMember])]));
    const noticed = await page.waitForSelector("#role-left", { timeout: 20000 }).then(() => true, () => false);
    // (The registry's list of the person's accounts, brought up to date: after the wait, so that it is not what was heard.)
    push([{ sender: "prod", service: "auth-multi", method: "refresh", data: { account: gone } }]);
    await page.waitForTimeout(6000);
    const goneWords = noticed ? (await page.locator("#role-left-words").innerText()).trim() : "(no blocking notice came up)";
    const window_ = await page.locator("#ask-strip").count();
    const out = p.log.filter((l) => /Transaction applied/.test(l)).length - appliedBefore;
    await shot("j-removed");
    say(noticed && goneWords.includes(gone) && window_ === 0 && out === 0 && (await rolePath()) === null && (await page.evaluate(() => window.__home.frames.length)) === 0, `j. TAKEN OUT OF THE ACCOUNT ON THE CHAIN WITH ITS FORM OPEN, NOTHING PRESSED: THE NOTICE COMES BY ITSELF within 20 s: "${goneWords}"; a question window: ${window_}; applied since the press: ${out}; role: ${JSON.stringify(await rolePath())}`);
    await page.locator("#role-left-ok").click({ timeout: 5000 }).catch(() => undefined);
    let jf;
    for (let i = 0; i < 60 && !(jf = frameOf(page, "profiles")); i++) await page.waitForTimeout(500);
    const jTold = await toldTo(jf);
    say(jTold === name, `j. on OK the app is loaded afresh and told ${jTold} (the person, ${name})`);

    // i. A ROLE THE FRAME DOES NOT CONFIRM AT ALL. The stack kept for this tab is made one of an account the person
    // has no role in (the same way through the dock as a role lost while the tab was away).
    await page.evaluate(([who, account]) => sessionStorage.setItem(`psibase-home-role:${who}`, JSON.stringify([{ account, name: account, level: "approve" }])), [name, other]);
    await page.goto(`${HOME}/@profiles/`);
    const up = await page.waitForSelector("#role-left", { timeout: 40000 }).then(() => true, () => false);
    await page.waitForTimeout(6000);
    const words = up ? (await page.locator("#role-left-words").innerText()).trim() : "(no blocking notice came up)";
    at = await page.evaluate(() => ({ frames: window.__home.frames, role: window.__home.role?.path ?? null }));
    const appFrames = page.frames().filter((x) => x.parentFrame() === page.mainFrame() && /^https:\/\/profiles\./.test(x.url())).length;
    const pressed = await page.locator("#me").click({ timeout: 2000 }).then(() => true, () => false);
    await shot("i-left-notice");
    say(/^You are no longer acting as .+\. You are now yourself, .+\.$/.test(words) && words.includes(other) && at.role === null && at.frames.length === 0 && appFrames === 0 && !pressed, `i. A ROLE THAT IS NOT CONFIRMED IS LEFT WITH A BLOCKING NOTICE, AND NO APP IS FRAMED UNTIL OK: "${words}"; ${JSON.stringify(at)}; frames of the app: ${appFrames}; the dock behind took a press: ${pressed}`);
    from = p.log.length;
    await page.locator("#role-left-ok").click({ timeout: 5000 }).catch(() => undefined);
    let pf;
    for (let i = 0; i < 60 && !(pf = frameOf(page, "profiles")); i++) await page.waitForTimeout(500);
    const after = await toldTo(pf);
    say((await page.locator("#role-left").count()) === 0 && after === name && (await rolePath()) === null && published(from).length === 0, `i. ON OK THE APP IN FRONT IS LOADED AFRESH AND TOLD ${after} (the person, ${name}); published by the OK: ${published(from).length}`);
    await shot("i-after-ok");

    // k. AN OWNED ACCOUNT (ROLES_OWNED=1: a chain whose auth-delg answers the roles hooks and whose registry lists
    // owned accounts). No layer has a page of its own: the dock's own sheet is the asking.
    if (process.env.ROLES_OWNED === "1") {
        // (A name with a digit: the free names' rule to come. It is typed with a hyphen after its second letter, below.)
        let owned = "ow" + rand() + "7";
        /** How often the passkey was asked so far: the uses the browser's passkey device counts, over all its passkeys. */
        const prompts = async () => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.reduce((n, c) => n + c.signCount, 0);
        /** A press where the thing is drawn: in the window as it stands, and nothing drawn over it there. */
        const pressSeen = async (selector, what) => {
            const loc = page.locator(selector).first();
            await loc.waitFor({ state: "visible", timeout: 30000 });
            let box = await loc.boundingBox();
            for (const end = Date.now() + 3000; Date.now() < end; ) {
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const next = await loc.boundingBox();
                const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
                box = next;
                if (still) break;
            }
            const vp = page.viewportSize();
            const inWindow = !!box && box.x >= 0 && box.y >= 0 && box.x + box.width <= vp.width && box.y + box.height <= vp.height;
            const onTop = inWindow && (await loc.evaluate((el) => {
                const r = el.getBoundingClientRect();
                const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
                return !!at && (el === at || el.contains(at));
            }));
            if (!inWindow || !onTop) say(false, `k. NOT WHERE A PERSON CAN PRESS IT (${vp.width}x${vp.height}): ${what}: ${JSON.stringify(box)}${inWindow ? "; something else is drawn over it" : ""}`);
            if (inWindow) await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
            else await loc.click({ timeout: 20000 });
        };
        // k0. THE DOCK'S OWN PAGE "New account" MAKES IT: the menu's row, a name typed, one press of "Create account".
        await page.goto(`${HOME}/`);
        await page.waitForFunction(() => window.__home?.account && !window.__home.role?.path, null, { timeout: T });
        await menu();
        await pressSeen("#panel-me #me-new-account", "the menu's row to make an account");
        const field = page.locator("#new-account .na-field");
        const unavailable = page.locator("#new-account #na-unavailable");
        await field.or(unavailable).first().waitFor({ state: "visible", timeout: 30000 });
        if (await unavailable.isVisible()) {
            // (The rule could not be asked of the owning service: what the browser was answered for its plugin is said.)
            say(false, `k0. THE "New account" PAGE HAS NO FIELD: "${(await page.locator("#new-account").innerText()).replace(/\s+/g, " ").trim()}"; ${p.log.filter((l) => /auth-delg/.test(l) && /^\[(http|failed)/.test(l)).slice(-6).join(" | ") || "nothing of auth-delg was answered worse than 200"}`);
            throw new Error("the New account page cannot be typed in: nothing of an owned account can be walked");
        }
        const wordsOf = async () => (await page.locator("#new-account").evaluate((el) => el.textContent ?? "").catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 400);
        // k0a. A NAME THAT IS TAKEN (the person's own), sent before the page has asked whether it is (Enter, as it is
        // typed): the owning service's own sentence is the reason the person reads, in front; nothing is made.
        await pressSeen("#new-account .na-field", "the New account page's field");
        from = p.log.length;
        before = applied();
        await page.keyboard.type(name, { delay: 5 });
        await page.keyboard.press("Enter");
        const refusal = page.locator("#new-account #na-refusal p").first();
        const refusedUp = await refusal.waitFor({ state: "visible", timeout: 60000 }).then(() => true, () => false);
        const refusalLine = refusedUp ? (await refusal.innerText()).trim() : await wordsOf();
        const refusalBox = refusedUp ? await refusal.boundingBox() : null;
        await shot("k-new-account-taken");
        say(refusedUp && refusalLine === `The name ${name} is already taken. Choose another.` && !!refusalBox && refusalBox.y + refusalBox.height <= page.viewportSize().height && applied() === before && (await page.locator("#new-account #na-use").count()) === 0, `k0. A TAKEN NAME (${name}) IS REFUSED IN THE OWNING SERVICE'S OWN SENTENCE, in front and in the window, and nothing is made: "${refusalLine}"; applied ${applied() - before}`);
        // k0b. WHAT IS TYPED BECOMES A NAME AS IT IS TYPED: a hyphen first, capitals, two hyphens together and a space
        // are typed, and the field holds a name that can be made, with nothing for the person to fix.
        const typed = `-${owned.slice(0, 2).toUpperCase()}--${owned.slice(2).toUpperCase()} `;
        owned = `${owned.slice(0, 2)}-${owned.slice(2)}`;
        await pressSeen("#new-account .na-field", "the New account page's field");
        await page.keyboard.press("ControlOrMeta+a");
        await page.keyboard.type(typed, { delay: 20 });
        const held = await field.inputValue();
        const canCreate = await page.locator("#new-account #na-go:not([disabled])").waitFor({ timeout: 30000 }).then(() => true, () => false);
        // (The page has asked whether it is taken by now, and says so.)
        const hint = await page.locator("#new-account #na-hint", { hasText: /\S/ }).waitFor({ timeout: 15000 }).then(() => page.locator("#new-account #na-hint").innerText(), () => "");
        say(held === owned && canCreate && hint.trim() === "Available" && (await page.locator("#new-account #na-refusal").isHidden()), `k0. "${typed}" TYPED IS ${held} IN THE FIELD, A NAME THAT CAN BE MADE, with nothing to fix: the page says "${hint.trim()}", Create account is ${canCreate ? "on" : "off"}`);
        await shot("k-new-account");
        const prompts0 = await prompts();
        from = p.log.length;
        before = applied();
        if (canCreate) {
            await pressSeen("#new-account #na-go", "the New account page's Create account");
            // A SECOND PRESS WHILE IT IS BEING MADE (the same place, at once; and Enter in the field): nothing more is sent.
            const go = await page.locator("#new-account #na-go").boundingBox();
            if (go) await page.mouse.click(go.x + go.width / 2, go.y + go.height / 2);
            await page.keyboard.press("Enter");
        }
        const made = await page.locator("#new-account #na-use").waitFor({ state: "visible", timeout: 90000 }).then(() => true, () => false);
        // (Every word of the page, with the service's own behind "Details".)
        const page0 = await wordsOf();
        await shot("k-new-account-made");
        sent = published(from);
        const prompts1 = await prompts();
        say(canCreate && made && sent.length === 1 && /^auth-delg::newaccount$/i.test(sent[0].join()) && applied() - before === 1 && prompts1 - prompts0 <= 1, `k0. THE DOCK'S "New account" PAGE MAKES AN ACCOUNT OWNED BY THE PERSON IN ONE TRANSACTION, pressed a second time while it was being made: the page then: "${page0}"; published ${JSON.stringify(sent)}; applied ${applied() - before}; passkey prompts for it: ${prompts1 - prompts0}`);
        // (NO STAND-IN: an account the page did not make is not made another way. What the browser was answered is said.)
        if (!made) throw new Error(`the New account page did not make ${owned}: nothing of an owned account can be walked. ${p.log.filter((l) => /auth-delg/.test(l) && /^\[(http|failed)/.test(l)).slice(-6).join(" | ")}`);
        // ("Use <name>": the page's one way on, into the account just made.)
        await pressSeen("#new-account #na-use", "the New account page's Use");
        const inIt = await page.waitForFunction(() => window.__home.role?.path?.length === 2, null, { timeout: T }).then(() => true, () => false);
        say(inIt && (await page.locator("#new-account").isHidden()), `k0. "Use ${owned}" ENTERS IT: role ${JSON.stringify(await rolePath())}`);
        if (!inIt) throw new Error(`${owned} was not entered: "${await wordsOf()}"`);
        const signedBefore = () => page.evaluate(() => window.__home.roleSigned.length);
        // k1. CANCEL: the sheet lists what the app asked for; no key is used and nothing is sent.
        ({ f, from, before } = await typeAndSave("Owned " + owned));
        const signed0 = await signedBefore();
        const prompts2 = await prompts();
        await page.waitForSelector("#ask-role-approve", { state: "visible", timeout: 30000 });
        let up = await sheet();
        await shot("k-owned-sheet");
        say(!!up && up.title === `As ${owned}` && up.lines.join() === "profiles · setProfile,profiles · setProvider" && up.open === 0 && up.cancel === "Cancel", `k1. BEFORE ANY KEY IS USED THE DOCK'S SHEET LISTS EVERY ACTION THE APP ASKED FOR, IN ORDER, Details closed: ${JSON.stringify(up)}`);
        // (A PHONE'S FINGER: at a narrow width each of the sheet's two buttons is 44 high at the least.)
        if (page.viewportSize().width < 500) {
            const sizes = await Promise.all(["#ask-role-approve", "#ask-role-close"].map(async (id) => ({ id, box: await page.locator(id).boundingBox() })));
            say(sizes.every((b) => !!b.box && b.box.height >= 43.5 && b.box.width >= 43.5), `k1. AT A PHONE'S WIDTH THE SHEET'S BUTTONS ARE 44 HIGH AT THE LEAST: ${sizes.map((b) => `${b.id} ${Math.round(b.box?.width ?? 0)}x${Math.round(b.box?.height ?? 0)}`).join(", ")}`);
        }
        say((await signedBefore()) === signed0 && applied() === before && published(from).length === 0 && (await prompts()) === prompts2, `k1. with the sheet up nothing is signed or sent, and the passkey was not asked: signed ${(await signedBefore()) - signed0}, applied ${applied() - before}, published ${published(from).length}, passkey prompts ${(await prompts()) - prompts2}`);
        await pressSeen("#ask-role-close", "the sheet's Cancel");
        await page.waitForFunction(() => !document.getElementById("ask-strip"), null, { timeout: 20000 });
        await page.waitForTimeout(8000);
        status = await f.locator("#save-status").innerText().catch(() => "?");
        say((await signedBefore()) === signed0 && applied() === before && published(from).length === 0 && (await prompts()) === prompts2 && !/Saved/.test(status) && !/^Proposed/.test(status), `k1. CANCEL USES NO KEY AND SENDS NOTHING: signed ${(await signedBefore()) - signed0}, applied ${applied() - before}, published ${JSON.stringify(published(from))}, passkey prompts ${(await prompts()) - prompts2}; the page: "${status}"`);
        // k2. APPROVE: one press, one transaction of the owner's, and the app is told it was SENT.
        const pressedBefore = approvals;
        ({ f, from, before } = await typeAndSave("Owned " + owned));
        await page.waitForSelector("#ask-role-approve", { state: "visible", timeout: 30000 });
        up = await sheet();
        say(!!up && up.lines.join() === "profiles · setProfile,profiles · setProvider" && (await signedBefore()) === signed0 && (await prompts()) === prompts2, `k2. the sheet again, before any key (passkey prompts ${(await prompts()) - prompts2}): ${JSON.stringify(up)}`);
        refused = await asked();
        await f.locator("#save-status", { hasText: /Saved|Not saved|Proposed/ }).waitFor({ timeout: 60000 }).catch(() => undefined);
        await page.waitForTimeout(8000);
        sent = published(from);
        status = await f.locator("#save-status").innerText().catch(() => "?");
        const noteUp = await page.locator("#role-note").count();
        await shot("k-owned-sent");
        const prompts3 = await prompts();
        say(!refused && approvals - pressedBefore === 1 && (await signedBefore()) === signed0 + 1 && sent.length === 1 && /^auth-delg::actas$/i.test(sent[0].join()) && applied() - before === 1 && prompts3 - prompts2 <= 1, `k2. AFTER ONE APPROVE, ONE TRANSACTION OF THE OWNER'S: not sent: ${refused}; Approve pressed ${approvals - pressedBefore}; signed ${(await signedBefore()) - signed0}; published ${JSON.stringify(sent)}; applied ${applied() - before}; passkey prompts ${prompts3 - prompts2}`);
        say(/Saved/.test(status) && !/Proposed/.test(status) && noteUp === 0, `k2. THE APP IS TOLD IT WAS SENT, and the dock says nothing of a proposal: the page: "${status}"; the dock's notice up: ${noteUp}`);
        // k3. THE MENU'S ROW, back as the person: whose it is, and no level.
        await menu();
        await pressSeen(`[data-role-return="${name}"]`, "the menu's way back to the person");
        await page.waitForFunction(() => !window.__home.role?.path, null, { timeout: T });
        await menu();
        const row = page.locator(`[data-role-enter="${owned}"]`);
        await row.waitFor({ timeout: 30000 });
        const rowWords = (await row.innerText()).replace(/\s+/g, " ").trim();
        say(rowWords.includes("Owned by you") && !/Approve|Propose|View/.test(rowWords), `k3. THE MENU'S ROW OF AN OWNED ACCOUNT says whose it is and no level: "${rowWords}"`);
    } else console.log("(k, an owned account, was not walked: ROLES_OWNED is not 1)");
} catch (e) {
    failed++;
    console.log("FAILED AT", String(e).slice(0, 500));
    // (Asked of a page that may be hung: each with a limit of its own.)
    console.log("role:", JSON.stringify(await limit.within(rolePath(), 5000, "(no answer in 5 s)")), "| ask:", await limit.within(strip(), 5000, "(no answer in 5 s)"), "| the console's last lines:\n" + p.log.slice(-25).join("\n").slice(0, 3500));
    console.log(limit.pending());
    await limit.within(shot("failed"), 10000, undefined);
}
console.log(failed ? `${failed} failed` : "all held");
limit.done();
await limit.within(browser.close(), 15000, undefined);
process.exit(failed ? 1 : 0);
