// owned.mjs <port> : ACTING AS AN ACCOUNT YOU OWN, in real Home on a scratch chain, one person from sign-up on.
//
//   person (auth-sig, a passkey of the walk's browser)  >  shop (auth-delg, owner: the person)
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"), with a picture of each stage in SHOTS:
//   a  the account that names the person its owner is in Home's account menu (the registry read it from auth-delg;
//      nothing was told to `roles`)
//   b  one press enters it: the bar says the account, the stack is confirmed by auth-delg's plugin (`level`)
//   c  an app opened then is told the OWNED account, not the person
//   d  one Save on the Profile page, as the owned account, is ONE transaction WHOSE EVERY ACTION IS SENT BY THE
//      OWNED ACCOUNT: the app's own actions as the dock's sheet listed them, signed with the person's own key (no
//      action of auth-delg wraps them); it is applied; the profile on the chain is the owned account's
//   e  the Wallet opened then is told the owned account
//
// The owned account is made from the command line (`auth-delg::newAccount(name, owner = the person)`, sent by the
// producer of a scratch chain: anybody may make an account that names a person its owner). Home's "New account"
// page is not this walk's.
//
// HOW IT IS RUN (a scratch chain of tools/apps-demo/demo-chain.sh: DevDefault with Roles; never somebody's demo),
// from a folder where `playwright-core` resolves, beside copies of Home's lib.mjs and walk-limit.mjs
// (packages/user/Home/ui/e2e):
//   PSIBASE=<the psibase binary> PSIBASE_HOST=<root host> PSIBASE_CA=<dev CA dir> NODE_EXTRA_CA_CERTS=<its ca.pem>
//   SHOTS=<folder for the pictures> OWNED_SOCKET=<the node's unix socket>
//   node owned.mjs <port>
// It ends "all held" or "<n> failed".
import { execFileSync } from "node:child_process";
import path from "node:path";
import { HOME, person, signUpAtWww, rand, shots, T, frameOf, root } from "./lib.mjs";
import { walkLimit } from "./walk-limit.mjs";
const need = (name) => process.env[name] || (console.error(`owned: ${name} is not set (see the top of this file)`), process.exit(2));
const A = ["-a", `http://${process.env.PSIBASE_HOST}/`, "--proxy", `unix:${need("OWNED_SOCKET")}`];
const cli = (args, input) => execFileSync(need("PSIBASE"), [...args, ...A], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
const push = (actions) => cli(["push", "-"], JSON.stringify(actions));
/** What an action of a service returns, read from the trace of a transaction the scratch chain's producer sends (a read: the action changes nothing). */
const reads = (service, method, data) => {
    const trace = JSON.parse(cli(["push", "--trace", "json", "-"], JSON.stringify([{ sender: "prod", service, method, data }])));
    let found;
    const walk = (x) => {
        if (found !== undefined || x === null || typeof x !== "object") return;
        if (!Array.isArray(x) && x.action?.method === method && x.action?.service === service && "retval" in x) return void (found = x.retval);
        for (const v of Array.isArray(x) ? x : Object.values(x)) walk(v);
    };
    walk(trace);
    return found;
};

const name = "op" + rand();
const shop = "sh" + rand();
// (ONE SIZE A RUN: VIEW=<width>x<height>, e.g. 1280x800 or 390x844; none: the library's own.)
const view = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const p = await (view ? person({ width: Number(view[1]), height: Number(view[2]) }) : person());
await signUpAtWww(p, name);
push([{ sender: "prod", service: "auth-delg", method: "newAccount", data: { name: shop, owner: name, mode: "requireNew" } }]);
console.log("signed up", name, "| owned account", shop, "| auth-delg says its owner is", JSON.stringify(reads("auth-delg", "getOwner", { owner: shop })), "and that the person may act as it at level", JSON.stringify(reads("auth-delg", "mayAct", { role: shop, person: name })));

const { page } = p;
let failed = 0;
const limit = walkLimit({ name: "owned", page, log: p.log, failed: () => failed });
const say = (ok, words) => (ok || failed++, limit.said(words), console.log(ok ? "ok  " : "FAIL", words));
const shot = (step) => page.screenshot({ path: path.join(shots, `owned-${step}.png`) });
const rolePath = () => page.evaluate(() => window.__home.role?.path ?? null);
const within = (promise, ms, otherwise) => Promise.race([promise, new Promise((r) => setTimeout(() => r(otherwise), ms))]);
/** Who the page of `frame` is told is signed in (common-lib's own answer). */
const toldTo = (frame) => (frame ? within(frame.evaluate(async () => (await import("/common/common-lib.js")).account.ready), 30000, "(no answer in 30 s)") : "(no frame)");
const loadAt = async (app, wait = 120) => {
    await page.goto(`${HOME}/@${app}/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    let frame;
    for (let i = 0; i < wait && !(frame = frameOf(page, app)); i++) await page.waitForTimeout(500);
    return frame;
};
const menu = async () => {
    const box = await page.locator("#me").boundingBox();
    await page.locator("#me").click({ position: { x: box.width - 8, y: box.height / 2 } });
};
/** The transactions the supervisor's frame published since log line `from`: each one's actions as "service::method", and who sends each (`senders`). */
const published = (from) => {
    const out = [];
    const seen = new Set();
    p.log.forEach((l, i) => {
        if (i < from || !/Publishing transaction/.test(l)) return;
        const sequence = /sequence (\d+) of/.exec(l)?.[1] ?? `line ${i}`;
        if (seen.has(sequence)) return;
        seen.add(sequence);
        const text = p.log.slice(i, i + 60).join(" ");
        const end = text.indexOf("Transaction applied");
        const part = end < 0 ? text : text.slice(0, end);
        const actions = part.slice(0, part.indexOf('"claims"') < 0 ? undefined : part.indexOf('"claims"'));
        out.push({ senders: [...actions.matchAll(/"sender": "([^"]+)"/g)].map((x) => x[1]), actions: [...actions.matchAll(/"service": "([^"]+)",?\s*(?:\[console\.log\])?\s*"method": "([^"]+)"/g)].map((x) => `${x[1]}::${x[2]}`) });
    });
    return out;
};
/** The Profile page's form, ready to type in (a new account's welcome page is left by its "Not now"). */
const profileForm = async () => {
    let f = await loadAt("profiles");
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
        f = await loadAt("profiles");
        await ready();
    }
    return f;
};

try {
    // a. THE MENU SHOWS IT.
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    await menu();
    const row = page.locator(`[data-role-enter="${shop}"]`);
    const shown = await row.waitFor({ timeout: 30000 }).then(() => true, () => false);
    const rowWords = shown ? (await row.innerText()).replace(/\s+/g, " ").trim() : "(no row)";
    await shot("a-menu");
    say(shown, `a. THE ACCOUNT THE PERSON OWNS IS IN HOME'S ACCOUNT MENU: "${rowWords}"`);
    if (!shown) throw new Error("the menu does not show the owned account: nothing further can be walked");

    // b. ONE PRESS ENTERS IT.
    await row.click({ timeout: 20000 });
    const entered = await page.waitForFunction((account) => window.__home.role?.path?.some((step) => (step.account ?? step) === account), shop, { timeout: T }).then(() => true, () => false);
    await page.waitForTimeout(3000);
    const bar = (await page.locator("#me").innerText()).replace(/\s+/g, " ").trim();
    const left = await page.locator("#role-left").count();
    const note = await page.evaluate(() => document.querySelector("#role-note span")?.textContent ?? null);
    await shot("b-entered");
    say(entered && bar.includes(shop) && left === 0 && note === null, `b. ONE PRESS ENTERS IT: role ${JSON.stringify(await rolePath())}; the bar says "${bar}"; left-notice ${left}; note ${JSON.stringify(note)}`);

    // c. AN APP OPENED THEN IS TOLD THE OWNED ACCOUNT.
    let f = await profileForm();
    const told = await toldTo(f);
    say(told === shop, `c. AN APP OPENED THEN (Profile) IS TOLD ${told} (the owned account, ${shop}; the person is ${name})`);

    // d. ONE SAVE AS THE OWNED ACCOUNT.
    await page.waitForTimeout(3000);
    await f.fill("#display-name", "Shop " + shop);
    const canSave = await f.locator("#save:not([disabled])").waitFor({ timeout: 15000 }).then(() => true, () => false);
    const from = p.log.length;
    if (canSave) await f.click("#save");
    // (The dock's window, where a layer asks or the send is refused: said as it is.)
    const outcome = await page
        .waitForFunction(() => document.getElementById("ask-role")?.dataset.outcome === "refused" || /Saved|Not saved|Proposed/.test(document.body.innerText) || [...document.querySelectorAll("iframe")].length > 0, null, { timeout: 5000 })
        .then(() => true, () => false);
    void outcome;
    // (THE DOCK'S OWN APPROVAL SHEET, where Home has one for a send in a role no layer's page asked about: its
    // "Approve" is pressed once, where it is drawn. Home roles-core.ts `mustApprove`.)
    let approved = 0;
    /** What the dock's sheet listed before the key was used: the app's actions, as "service::method". */
    let listed = [];
    const done = f.locator("#save-status", { hasText: /Saved|Not saved|Proposed/ });
    for (const until = Date.now() + 90000; Date.now() < until && !(await done.count()); await page.waitForTimeout(250)) {
        const approve = page.locator("#ask-role-approve");
        if (approved || !(await approve.isVisible().catch(() => false))) continue;
        await shot("d-sheet");
        listed = (await page.locator("#ask-approve-list .what").allInnerTexts()).map((line) => line.trim().replace(" · ", "::"));
        // (A PHONE'S FINGER: at a narrow width each of the sheet's two buttons is 44 high at the least. Home roles.css.)
        if (page.viewportSize().width < 500) {
            const sizes = await Promise.all(["#ask-role-approve", "#ask-role-close"].map(async (id) => ({ id, box: await page.locator(id).boundingBox() })));
            say(sizes.every((b) => !!b.box && b.box.height >= 43.5 && b.box.width >= 43.5), `d0. AT A PHONE'S WIDTH THE DOCK'S SHEET'S BUTTONS ARE 44 HIGH AT THE LEAST: ${sizes.map((b) => `${b.id} ${Math.round(b.box?.width ?? 0)}x${Math.round(b.box?.height ?? 0)}`).join(", ")}`);
        }
        await approve.click({ timeout: 5000 });
        approved++;
    }
    const status = await done.waitFor({ timeout: 5000 }).then(() => f.locator("#save-status").innerText(), () => "(no status in 90 s)");
    const window_ = await page.evaluate(() => ({ strip: [...document.querySelectorAll("#ask-strip li")].map((li) => `${li.textContent}:${li.dataset.state}`).join(" > "), refused: document.getElementById("ask-role")?.dataset.outcome ?? null, words: document.getElementById("ask-app")?.textContent ?? null, note: document.querySelector("#role-note span")?.textContent ?? null }));
    await page.waitForTimeout(4000);
    await shot("d-saved");
    const sent = published(from);
    // (The save's own transaction: the one that has an action of the Profile app.)
    const mine = sent.filter((t) => t.actions.some((a) => /^profiles::/i.test(a)));
    const wrapped = sent.filter((t) => t.actions.some((a) => /^auth-delg::/i.test(a)));
    const applied = p.log.slice(from).filter((l) => /Transaction applied/.test(l)).length;
    const onChain = JSON.stringify(reads("profiles", "getProfile", { account: shop }) ?? null).slice(0, 200);
    const personsOwn = JSON.stringify(reads("profiles", "getProfile", { account: name }) ?? null).slice(0, 200);
    say(
        canSave && approved === 1 && mine.length === 1 && wrapped.length === 0 && listed.length >= 1 && mine[0].actions.join() === listed.join() && mine[0].senders.length === mine[0].actions.length && mine[0].senders.every((sender) => sender === shop) && applied >= 1 && onChain.includes("Shop " + shop) && !personsOwn.includes("Shop " + shop),
        `d. ONE SAVE AS THE OWNED ACCOUNT IS ONE TRANSACTION, EVERY ACTION SENT BY THE OWNED ACCOUNT ${shop} (none by the person, none of auth-delg), THE APP'S OWN ACTIONS AS THE SHEET LISTED THEM (${JSON.stringify(listed)}), AND THE PROFILE CHANGED IS THE OWNED ACCOUNT'S: published ${JSON.stringify(sent)}; applied ${applied}; the chain's profile of ${shop}: ${onChain}; of the person: ${personsOwn}`,
    );
    // d2. WHAT THE PERSON READS OF A SEND THAT RAN: that it was saved. Never "Proposed for <name> — waiting for
    // approval": nothing waits, the account's own one transaction did it.
    say(/Saved/.test(status) && !/Proposed|waiting for approval/.test(status) && !/Proposed|waiting for approval/.test(window_.note ?? ""), `d2. THE PERSON IS TOLD IT WAS SENT, not that it waits for approval: the page says "${status}"; the dock's sheet approved ${approved} time(s); the dock ${JSON.stringify(window_)}`);

    // e. THE WALLET IS TOLD THE OWNED ACCOUNT.
    const wallet = await loadAt("tokens");
    const walletTold = await toldTo(wallet);
    await page.waitForTimeout(3000);
    await shot("e-wallet");
    say(walletTold === shop, `e. THE WALLET OPENED THEN IS TOLD ${walletTold} (the owned account, ${shop})`);
} catch (e) {
    failed++;
    console.log("FAIL (the walk stopped):", String(e?.message ?? e).slice(0, 400));
    await shot("stopped").catch(() => undefined);
}
limit.done();
const errors = p.log.filter((l) => /console\.error/.test(l)).slice(-12);
if (failed) console.log("the last console errors:\n" + errors.map((l) => "   " + l.slice(0, 300)).join("\n"));
console.log(failed ? `${failed} failed` : "all held");
await p.context?.browser()?.close().catch(() => undefined);
process.exit(failed ? 1 : 0);
