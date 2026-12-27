// THE ACCOUNT PAGE, WALKED: two people, a headless browser each, a chain with the identity gate on.
//
//     node account-page.mjs <https port>      PSIBASE_HOST, PSIBASE_CA as Home's walks; SHOTS: where pictures go
//
// It is run from a directory that also holds Home's walk library (packages/user/Home/ui/e2e/lib.mjs), the tree's
// account codec (packages/shared-ui/lib: account-codec.ts, account-model.ts, account-form.ts; node 22.18 or later
// runs them as they are) and playwright.
//
// THE STORY. A signs up. A makes an invite and B signs up with it, so A is B's recovery partner. Each opens the
// account page at Home's address for the account service (home/@auth-sig/) and it is held to the chain's own record:
// status, the two keys, the recovery partner, the two waits, whom A can help. B asks for a change that waits for the
// partner (in "Account & keys", where the passkey is: this page opens it and signs nothing); B's page says the
// account is paused and why; A's page shows the request under "People you can help", A presses Confirm, and the
// chain and both pages show the change made. Then People and Waiting, which are sample data and say so. (The
// drawing of Waiting is the one auth-multi's page draws, with the service's own data there: main.js is shared.)
//
// WHAT B ASKS FOR is a new recovery partner, not a new owner key: nothing on the network can ask for a new owner
// key today (NOTES.md), and the page says so on its disabled button, which is walked.
//
// PLANTED FAULTS (each a one-line change of the page, made by the runner before the page is put on the chain; the
// step that must fail is named). The walk passes only with none planted:
//   PLANT=partner-lies     security-data.js reports no recovery partner       -> "the page of A is the chain's record of A"
//   PLANT=details-leak     main.js prints what checks the key outside Details -> "the plumbing's words are behind Details"
//   PLANT=confirm-nothing  security-data.js confirmFor sends nothing          -> "A presses Confirm"
//   PLANT=no-reread        main.js never reads again by itself                 -> "A's page shows it under "People you can help" without a reload"
//   PLANT=sample-as-live   main.js marks every tab "Live data"                -> "People is sample data and says so"
// (The runner: forum-build/roles-page/deploy.sh plant <name>; see NOTES.md.)
// And one in the drawing this page shares with auth-multi's, planted by hand (the page packed and installed with it):
//   main.js: a card's "Review" goes nowhere                                   -> "Waiting is sample data and says so: a card has "Review" alone ..."
import { mkdirSync } from "node:fs";
import { accountNumber } from "./account-codec.ts";
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpStatus, step } from "./lib.mjs";

const APP = "auth-sig";
/** Pictures for the board: flat, lowercase names. */
const BOARD = process.env.BOARD_SHOTS ?? shots;
mkdirSync(BOARD, { recursive: true });
const shot = (p, name) => p.page.screenshot({ path: `${BOARD}/social-rolesdemo-${name}.png`, fullPage: false });

const a = await person();
const b = await person();
// THE TWO NAMES: nine characters, a letter first, with a digit (a name a person can have for nothing), AND OF THE
// READABLE KIND (gofractally/psibase#2608): an account's number keeps the name's spelling only where the name's code
// fits it, and any other name is stored hashed: of the nine letters this walk drew before (a or b, six letters, "ap")
// a quarter and four in ten; of this shape, with its digit, nine in ten. A name is drawn until one is readable (by
// the tree's own codec), so that a run does not differ from the next by the kind of its people's names; what the
// page shows of an account whose name is hashed is not what this walk holds.
const named = (first) => {
    for (let i = 0; i < 10000; i += 1) {
        const name = `${first}${rand().slice(0, 5)}${Math.floor(Math.random() * 10)}ap`;
        if (accountNumber(name) < 1n << 63n) return name;
    }
    throw new Error(`no readable name was found under ${first} in 10000 tries`);
};
const A = named("a");
const B = named("b");

const atHome = (p, who) => async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === who;
/**
 * The chain's own record of an account, asked by a signed-in page through its own host. (Of a key only its number
 * is asked here. A KEY'S CHECKER is the hash of its code, 32 bytes, and never a name: holding what Details says of
 * it against the record's hash and the node's list of checkers comes with the record's new form.)
 */
const record = async (p, name) => {
    const said = await p.page.evaluate(async (name) => {
        const reply = await fetch("/proxy/auth-sig/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ account(name: "${name}") { state stateUntil partner pauseSeconds freezeSeconds owner { seq } active { seq } pending { kind partner } } }`, cache: "no-store" });
        return reply.text();
    }, name);
    return JSON.parse(said).data.account;
};
/** The account page's frame in the dock, once it shows the tab `tab` for `who`. */
const pageOf = async (p, who, tab = "security") => {
    await p.page.waitForFunction(([app, root]) => [...document.querySelectorAll("iframe")].some((f) => f.src.includes(`//${app}.${root}`)), [APP, root], { timeout: T });
    for (const end = Date.now() + T; ; ) {
        const f = frameOf(p.page, APP);
        if (f && (await f.locator(`#tab[data-tab="${tab}"]`).count().catch(() => 0)) && (await f.locator(`h1[data-account="${who}"]`).count().catch(() => 0))) return f;
        if (Date.now() > end) throw new Error(`the account page did not show ${tab} for ${who}: ${f ? (await f.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300) : "no frame"}`);
        await p.page.waitForTimeout(250);
    }
};
/** Opens the page at Home's address for the account service and, for another tab than the first, presses that tab. */
const open = async (p, who, tab = "security") => {
    await p.page.goto(`${HOME}/@${APP}/`);
    const f = await pageOf(p, who, "security");
    if (tab === "security") return f;
    await f.locator(`.ptabs:visible [data-tab="${tab}"], nav.sa-tabs:visible [data-tab="${tab}"]`).first().click();
    return pageOf(p, who, tab);
};
/** "Account & keys" in the dock's frame (the sign-in page's manage step), once it shows an account. */
const keysOf = async (p) => {
    for (const end = Date.now() + T; ; ) {
        const f = p.page.frames().find((x) => x.parentFrame() === p.page.mainFrame() && x.url().startsWith(`${originOf("supervisor")}/sign-in.html`));
        if (f && (await f.locator("#view-manage:not([hidden]) .si-panel-title").isVisible().catch(() => false))) return f;
        if (Date.now() > end) throw new Error(`Account & keys did not open in the dock: ${f ? (await f.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 200) : "no frame"}`);
        await p.page.waitForTimeout(300);
    }
};
const card = (f, name) => f.locator(`[data-card="${name}"]`);
const textOf = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const hoursOf = (seconds) => (seconds % 86400 === 0 && seconds >= 172800 ? `${seconds / 86400} days` : `${seconds / 3600} hour${seconds === 3600 ? "" : "s"}`);
const daysOf = (seconds) => `${seconds / 86400} day${seconds === 86400 ? "" : "s"}`;

/** Holds the Sign-in & security tab in `f` to the chain's record `r` of `who`. */
const heldToChain = async (f, who, r) => {
    check((await card(f, "status").getAttribute("data-state")) === (r.state.toLowerCase() === "normal" ? "ok" : r.state.toLowerCase()), `the status card says ${await card(f, "status").getAttribute("data-state")}; the chain: ${r.state}`);
    check((await card(f, "sign-in-key").getAttribute("data-sequence")) === String(r.active.seq), `the sign-in key card is of key number ${await card(f, "sign-in-key").getAttribute("data-sequence")}; the chain: ${r.active.seq}`);
    check((await card(f, "owner-key").getAttribute("data-sequence")) === String(r.owner.seq), `the owner key card is of key number ${await card(f, "owner-key").getAttribute("data-sequence")}; the chain: ${r.owner.seq}`);
    const partner = await card(f, "recovery").getAttribute("data-partner");
    check(partner === (r.partner ?? ""), `the recovery card names "${partner}"; the chain: ${r.partner}`);
    const recovery = await textOf(card(f, "recovery"));
    check(recovery.includes(r.partner ? `@${r.partner} can help you recover this account.` : "Nobody can help you recover this account."), `the recovery card: "${recovery}"`);
    check((await f.locator('[data-warning="no-partner"]').count()) === (r.partner ? 0 : 1), "the no-partner warning is shown exactly when there is no partner");
    check((await textOf(f.locator('[data-wait="pause"]'))) === hoursOf(r.pauseSeconds) && (await textOf(f.locator('[data-wait="freeze"]'))) === daysOf(r.freezeSeconds), `the waits: ${await textOf(f.locator('[data-wait="pause"]'))}, ${await textOf(f.locator('[data-wait="freeze"]'))}; the chain: ${r.pauseSeconds} s, ${r.freezeSeconds} s`);
    check((await f.locator(".data-note").getAttribute("data-source")) === "live", "the tab does not say its data is live");
};

let signup;
await step(a, `${A} signs up by passkey and is in Home`, async () => {
    // (The account that invites here, as the sign-up service says it to anybody: its `/status`. Its `/inviter` is
    // the administrator's, and a node started as an operator starts one answers that to nobody else.)
    signup = { account: (await signUpStatus()).inviter };
    check(typeof signup.account === "string" && signup.account.length > 0, `the sign-up service names no account that invites: ${JSON.stringify(signup)}`);
    await a.page.goto(`${originOf("x-signup")}/?${new URLSearchParams({ app: "home", path: "/" })}`);
    await a.page.waitForSelector("#providers button", { timeout: T });
    a.arrived = undefined;
    await carryOn(a, A, async () => a.arrived !== undefined && (await atHome(a, A)()), 150000);
    const r = await record(a, A);
    check(r?.partner === signup.account, `the chain's record of ${A}: ${JSON.stringify(r)}`);
    return `recovery partner @${r.partner}`;
});

await step(a, `${A} makes an invite in the Invite app, and ${B} signs up with it on another device: ${A} is ${B}'s recovery partner`, async () => {
    await a.page.goto(`${HOME}/@invite/`);
    await a.page.waitForFunction((root) => [...document.querySelectorAll("iframe")].some((f) => f.src.includes(`//invite.${root}`)), root, { timeout: T });
    let f;
    for (const end = Date.now() + T; !(f = frameOf(a.page, "invite")) || !(await f.locator("#create-invite:not([disabled])").isVisible().catch(() => false)); ) {
        if (Date.now() > end) throw new Error(`the Invite app did not offer an invite: ${f ? await textOf(f.locator("body")) : "no frame"}`);
        await a.page.waitForTimeout(300);
    }
    await f.fill("#whom", "B");
    await f.fill("#fuel", "20");
    await f.fill("#gift", "0");
    await f.waitForSelector("#create-invite:not([disabled])", { timeout: T });
    await f.click("#create-invite");
    // (The invite is paid from A's wallet: the Wallet asks, in Home's window, and A approves there.)
    for (const end = Date.now() + T; !(await f.evaluate(() => !document.getElementById("ready").hidden && /\/i\//.test(document.getElementById("link").textContent ?? "")).catch(() => false)); ) {
        if (Date.now() > end) throw new Error(`no invite was made: ${await textOf(f.locator("body"))}`);
        for (const ask of a.page.frames().filter((x) => new URL(x.url() || "about:blank").host === `tokens.${root}`)) await ask.locator("button", { hasText: /^Approve / }).first().click({ timeout: 1000 }).catch(() => {});
        await a.page.waitForTimeout(400);
    }
    const link = (await f.locator("#link").innerText()).trim();
    await b.page.goto(/^https?:/.test(link) ? link : `https://${link}`);
    b.arrived = undefined;
    await carryOn(b, B, async () => b.arrived !== undefined && (await atHome(b, B)()), 150000);
    const r = await record(b, B);
    check(r?.partner === A, `the chain's record of ${B}: ${JSON.stringify(r)}`);
    return `invite ${link}; ${B}'s recovery partner is @${r.partner}`;
});

// THIS DEVICE'S RECORD OF THE ACCOUNT. An account made on the vault's page (an invite's sign-up) is in Home with no
// record of it at the sign-in page: "Account & keys" then shows "Log in" for it, in the dock's frame as in a tab of
// its own, from Home's own menu as from this page's buttons. So each person logs in there once (the name, then the
// passkey at the vault's page), as a person would, before the walk uses "Account & keys".
const logsIn = async (p, who) => {
    const { page } = p;
    await page.goto(`${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ step: "manage", app: "home", path: "/", account: who })}`);
    let typed = false;
    const managing = () => page.locator("#view-manage:not([hidden]) .si-panel-title").isVisible().catch(() => false);
    for (const end = Date.now() + 90000; !(await managing()) && !(typed && (await atHome(p, who)().catch(() => false))); ) {
        if (Date.now() > end) throw new Error(`${who} was not logged in at the sign-in page; the tab is at ${page.url().slice(0, 140)}`);
        const go = page.locator("button.si-btn", { hasText: `Continue as ${who}` });
        if (await go.isVisible().catch(() => false)) await go.click().catch(() => {});
        else if (!typed && (await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
            await page.fill("#start-name", who);
            await page.click("#btn-create");
            typed = true;
        } else if (await page.locator("#act:not([hidden])").isVisible().catch(() => false)) await page.click("#act").catch(() => {});
        await page.waitForTimeout(300);
    }
    await page.goto(`${HOME}/`);
    await page.waitForFunction((who) => window.__home?.account === who, who, { timeout: T });
    return typed;
};
await step(a, `${A} and ${B} each log in once at the sign-in page (the name, then the passkey), so that "Account & keys" knows them on their device`, async () => {
    const typed = [await logsIn(a, A), await logsIn(b, B)];
    return typed.every(Boolean) ? "both were asked to log in: the sign-in page had no record of an account made by an invite" : `asked to log in: ${typed.join(", ")}`;
});

let fa;
await step(a, `the page of ${A}, opened at Home's address for the account service, is the chain's record of ${A}; under "People you can help" it names ${B} and nothing waits`, async () => {
    fa = await open(a, A);
    const r = await record(a, A);
    await heldToChain(fa, A, r);
    const none = card(fa, "help-none");
    await none.waitFor({ timeout: T });
    check(((await none.getAttribute("data-accounts")) ?? "").split(" ").includes(B), `whom ${A} can help: "${await none.getAttribute("data-accounts")}"`);
    await shot(a, "security");
    return `status ${r.state}, sign-in key ${r.active.seq}, owner key ${r.owner.seq}, partner @${r.partner}, waits ${hoursOf(r.pauseSeconds)} / ${daysOf(r.freezeSeconds)}; can help: ${await none.getAttribute("data-accounts")}`;
});

await step(a, "the plumbing's words are behind Details: none on the tab until a card's Details is opened, and then what checks the key and the chain's own key number", async () => {
    const r = await record(a, A);
    const closed = await textOf(fa.locator("#tab"));
    for (const word of ["Checked by", "Sequence", "auth-sig", "claim", "threshold"]) check(!closed.includes(word), `"${word}" is on the tab with every Details closed`);
    await card(fa, "sign-in-key").locator(".disc button.sum").click();
    const opened = await textOf(card(fa, "sign-in-key").locator(".disc .inner"));
    check(opened.includes("Checked by ") && opened.includes(`Sequence ${r.active.seq}`), `the Details of the sign-in key: "${opened}"`);
    await shot(a, "security-details");
    await card(fa, "sign-in-key").locator(".disc button.sum").click();
    return `Details: "${opened}"`;
});

await step(a, `"Replace owner key" is shown, cannot be pressed, and says why; "Update key" opens Account & keys for ${A} in the dock, and nothing was signed`, async () => {
    const replace = fa.locator('[data-do="replace-owner-key"]');
    check(await replace.isDisabled(), '"Replace owner key" can be pressed');
    const why = await textOf(fa.locator("#why-not-owner"));
    check(/^Not available yet/.test(why), `its reason: "${why}"`);
    const before = await record(a, A);
    await fa.locator('[data-do="update-key"]').click();
    await a.page.waitForFunction(() => window.__home?.active === "supervisor", null, { timeout: T });
    const keys = await keysOf(a);
    const title = await textOf(keys.locator("#view-manage .si-panel-title"));
    check(title === A, `Account & keys is open for "${title}"`);
    await shot(a, "update-key-hand-over");
    const after = await record(a, A);
    check(after.active.seq === before.active.seq, "the sign-in key changed without the passkey being asked");
    fa = await open(a, A);
    return `reason: "${why}"; Account & keys opened for ${title}`;
});

let fb;
await step(b, `the page of ${B} is the chain's record of ${B}: its recovery partner is @${A}`, async () => {
    fb = await open(b, B);
    const r = await record(b, B);
    await heldToChain(fb, B, r);
    check(r.partner === A, `${B}'s partner on the chain is ${r.partner}`);
    check((await fb.locator("h2", { hasText: "People you can help" }).count()) === 0, `${B} is nobody's recovery partner and is shown "People you can help"`);
    return `partner @${r.partner}`;
});

await step(b, `${B} presses "Change" on the Recovery card: Account & keys opens; there ${B} asks for @${signup?.account} as recovery partner and confirms with the passkey; the chain has ${B} paused with the change pending`, async () => {
    await fb.locator('[data-do="change-partner"]').click();
    await b.page.waitForFunction(() => window.__home?.active === "supervisor", null, { timeout: T });
    const keys = await keysOf(b);
    await keys.click('#view-manage .si-tab:has-text("Security")');
    // (The field is found as a person finds it: the one beside "Change recovery partner". Its placeholder is an
    // example of a name now, Supervisor's name-fields.ts, and says nothing a walk could hold it by.)
    await keys.fill('#view-manage form:has(button:has-text("Change recovery partner")) input', signup.account);
    await keys.click('#view-manage button:has-text("Change recovery partner")');
    // The tab goes to the vault's page for the passkey and comes back to the dock; whatever it shows on the way is answered.
    for (const end = Date.now() + 120000; ; ) {
        const page = b.page;
        const host = new URL(page.url()).host;
        if (host === `home.${root}` && (await record(b, B).catch(() => null))?.pending) break;
        if (Date.now() > end) throw new Error(`the change was not asked for; the tab is at ${page.url()}: ${(await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        if (host.startsWith("vault.") && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) await page.click("#act").catch(() => {});
        await page.waitForTimeout(400);
    }
    const r = await record(b, B);
    check(r.state.toLowerCase() === "paused" && r.pending.kind === "partner" && r.pending.partner === signup.account, `the chain's record of ${B}: ${JSON.stringify(r)}`);
    await shot(b, "asked-in-account-and-keys");
    return `state ${r.state}, pending ${JSON.stringify(r.pending)}`;
});

await step(b, `B's page says the account is paused, until when, what waits and that @${A} can confirm or reject it`, async () => {
    fb = await open(b, B);
    await fb.locator('[data-card="status"][data-state="paused"]').waitFor({ timeout: 30000 });
    const said = await textOf(card(fb, "status"));
    check(said.includes("Paused until") && said.includes(`A change of recovery partner to @${signup.account} is waiting.`) && said.includes(`@${A} confirms it`) && said.includes(`@${A} can also reject it`), `the status card: "${said}"`);
    await heldToChain(fb, B, await record(b, B));
    await shot(b, "paused");
    return `"${said}"`;
});

await step(a, `${A}'s page shows it under "People you can help" without a reload: @${B} wants @${signup?.account} as their recovery partner, with Reject and Confirm`, async () => {
    const help = fa.locator(`[data-card="help"][data-account="${B}"]`);
    await help.waitFor({ timeout: 40000 });
    check((await help.getAttribute("data-what")) === "change-partner", `what waits: ${await help.getAttribute("data-what")}`);
    const said = await textOf(help);
    check(said.includes(`@${B} wants @${signup.account} as their recovery partner`) && said.includes(`Confirm only if @${B} told you about it themselves.`), `the card: "${said}"`);
    const buttons = await help.locator("button").allInnerTexts();
    check(buttons.join("|") === "Reject|Confirm", `the card offers: ${buttons.join(" | ")}`);
    await help.scrollIntoViewIfNeeded();
    await shot(a, "help-request");
    return `"${said}"`;
});

await step(a, `A presses Confirm: one transaction of ${A}'s own; the chain has @${signup?.account} as ${B}'s recovery partner and ${B} in use again; the request is gone from ${A}'s page`, async () => {
    await fa.locator(`[data-card="help"][data-account="${B}"] [data-do="confirm"]`).click();
    for (const end = Date.now() + 60000; ; ) {
        const r = await record(a, B);
        if (r.partner === signup.account && r.state.toLowerCase() === "normal" && !r.pending) break;
        if (Date.now() > end) throw new Error(`after Confirm the chain's record of ${B} is ${JSON.stringify(r)}; ${A}'s page: "${await textOf(fa.locator("#tab"))}"`.slice(0, 600));
        await a.page.waitForTimeout(500);
    }
    await fa.locator(`[data-card="help"][data-account="${B}"]`).waitFor({ state: "detached", timeout: 30000 });
    // (B has another partner now: A helps nobody, and the section is gone with the last account.)
    check((await fa.locator('[data-card="help"]').count()) === 0, "a request is still shown");
    await shot(a, "confirmed");
    return `${B}: partner @${(await record(a, B)).partner}, in use`;
});

await step(b, `${B}'s page, read again by itself, shows the account in use and @${signup?.account} as the recovery partner`, async () => {
    await fb.locator('[data-card="status"][data-state="ok"]').waitFor({ timeout: 40000 });
    await heldToChain(fb, B, await record(b, B));
    await shot(b, "after-confirm");
    return await textOf(card(fb, "recovery").locator(".sub2"));
});

await step(a, "People is sample data and says so; Sign-in & security says its data is live", async () => {
    fa = await open(a, A, "people");
    const note = fa.locator(".data-note");
    check((await note.getAttribute("data-source")) === "sample" && /^Sample data/.test(await textOf(note)), `the People tab's line: "${await textOf(note)}" (${await note.getAttribute("data-source")})`);
    check((await fa.locator(`.prow[data-member="${A}"]`).count()) === 1, "the People tab does not list the account's own person");
    await shot(a, "people");
    // A change, to its question: nothing is sent, and the page says so.
    await fa.locator('button.switch[aria-label="Public"]').click();
    await fa.locator('[data-do="save"]').click();
    await fa.locator("[data-preview]").waitFor({ timeout: T });
    await shot(a, "people-save");
    await fa.locator('[data-do="save"]').click();
    const said = await textOf(fa.locator("#said"));
    check(/^Sample data: nothing was sent/.test(said), `after saving: "${said}"`);
    return `"${await textOf(note)}"`;
});

await step(a, 'Waiting is sample data and says so: a card has "Review" alone, which opens the proposal; what it would do is said in full, the proposer\'s reason set apart as theirs, with the approving controls in the window; "Approve and send" ends in "Sent", and nothing was sent', async () => {
    fa = await open(a, A, "waiting");
    const note = fa.locator(".data-note");
    check((await note.getAttribute("data-source")) === "sample", `the Waiting tab's line: "${await textOf(note)}"`);
    const cards = fa.locator(".card[data-proposal]");
    const rows = await cards.count();
    check(rows >= 2, `the Waiting tab shows ${rows} proposals`);
    // ONE CONTROL ON A CARD, "Review": a card approves nothing. The reason is the proposer's, quoted under their name.
    for (let i = 0; i < rows; i += 1) {
        const offers = await cards.nth(i).locator("button").evaluateAll((all) => all.map((b) => b.textContent.trim()));
        check(offers.length === 1 && offers[0] === "Review", `the card of proposal ${await cards.nth(i).getAttribute("data-proposal")} offers ${JSON.stringify(offers)}`);
        check((await cards.nth(i).locator("blockquote.said[data-said-by] q").count()) === 1, `the card of proposal ${await cards.nth(i).getAttribute("data-proposal")} does not quote its proposer's reason`);
    }
    await shot(a, "waiting");
    const first = await cards.first().getAttribute("data-proposal");
    const reason = await textOf(cards.first().locator("blockquote.said q"));
    await cards.first().locator('[data-do="open"]').click();
    await fa.locator(".finish [data-do=approve]").waitFor({ timeout: T });
    check(new URL(fa.url()).hash.endsWith(`/waiting/${first}`), `"Review" of proposal ${first} opened ${new URL(fa.url()).hash}`);
    check((await fa.locator(".data-note").getAttribute("data-source")) === "sample", "the proposal's page does not say it is sample data");
    // WHAT IT WOULD DO, IN FULL: every action is said (its lines, or plainly that this page cannot say), and the
    // reason is quoted under the proposer's name, never in the page's own voice.
    const actions = await fa.locator(".told .says[data-action]").evaluateAll((all) => all.map((one) => ({ known: one.dataset.known, lines: one.querySelectorAll("[data-line]").length, cannot: one.querySelector("[data-cannot-say]")?.textContent ?? null })));
    check(actions.length >= 1 && actions.every((one) => (one.known === "true" ? one.lines > 0 && one.cannot === null : one.lines === 0 && one.cannot === "This page cannot say what this does.")), `what proposal ${first} would do, as its page says it: ${JSON.stringify(actions)}`);
    check((await fa.locator(".facts blockquote.said[data-said-by] q").count()) === 1 && (await textOf(fa.locator(".facts blockquote.said q"))) === reason, `the reason on the proposal's page: ${JSON.stringify(await fa.locator("blockquote.said").allInnerTexts())}`);
    const ownVoice = await fa.locator("#page").evaluate((root) => {
        const copy = root.cloneNode(true);
        copy.querySelectorAll("[data-said-by]").forEach((theirs) => theirs.remove());
        return copy.textContent;
    });
    check(!ownVoice.includes(reason), "the reason is said in the page's own words too");
    // THE APPROVING CONTROLS ARE IN THE WINDOW, without scrolling.
    const offers = await fa.locator(".decide button").evaluateAll((all) => all.map((b) => b.textContent.trim()));
    check(offers.length === 2 && offers[0] === "Reject" && offers[1] === "Approve and send", `the proposal's page offers ${JSON.stringify(offers)}`);
    const box = await fa.locator(".finish [data-do=approve]").boundingBox();
    const win = a.page.viewportSize();
    check(box && box.y >= 0 && box.y + box.height <= win.height && box.x >= 0 && box.x + box.width <= win.width, `"Approve and send" is not in the window (${win.width}x${win.height}): ${JSON.stringify(box)}`);
    await shot(a, "proposal");
    await fa.locator(".finish [data-do=approve]").click();
    await fa.locator(".finish button", { hasText: "Sent" }).waitFor({ timeout: T });
    const said = await textOf(fa.locator("#said"));
    check(/^Sample data: nothing was sent/.test(said), `after approving: "${said}"`);
    await shot(a, "proposal-sent");
    return `${rows} sample proposals, each with "Review" alone; proposal ${first}: ${actions.length} action(s) said, [${offers.join(", ")}] at y ${Math.round(box.y)} to ${Math.round(box.y + box.height)} of ${win.height}; "${said}"`;
});

await step(b, "on a phone (390 pt wide) the tabs are a bar along the bottom of at least 49 pt, every button is at least 44 pt tall, and nothing is wider than the screen", async () => {
    await b.page.setViewportSize({ width: 390, height: 844 });
    fb = await open(b, B);
    await fb.locator("body[data-width=narrow]").waitFor({ timeout: T });
    const m = await fb.evaluate(() => {
        const bar = document.querySelector("nav.sa-tabs").getBoundingClientRect();
        const low = [...document.querySelectorAll("#tab button.go, nav.sa-tabs button")].map((e) => ({ text: e.textContent.trim(), h: e.getBoundingClientRect().height })).filter((e) => e.h < 44);
        return { bar: bar.height, barAtBottom: Math.abs(bar.bottom - window.innerHeight) < 2, topTabs: getComputedStyle(document.querySelector(".ptabs")).display, low, wide: document.documentElement.scrollWidth - window.innerWidth };
    });
    check(m.bar >= 49 && m.barAtBottom && m.topTabs === "none", `the tab bar: ${JSON.stringify(m)}`);
    check(m.low.length === 0, `lower than 44 pt: ${JSON.stringify(m.low)}`);
    check(m.wide <= 0, `the page is ${m.wide} px wider than the screen`);
    await shot(b, "phone");
    return JSON.stringify({ bar: m.bar });
});

await step(b, "the page takes the device's scheme while the person's choice is Auto: dark and light differ, and each is the palette's own ground", async () => {
    const ground = () => fb.evaluate(() => getComputedStyle(document.body).backgroundColor);
    await b.page.emulateMedia({ colorScheme: "dark" });
    await b.page.waitForTimeout(400);
    const dark = await ground();
    await shot(b, "phone-dark");
    await b.page.emulateMedia({ colorScheme: "light" });
    await b.page.waitForTimeout(400);
    const light = await ground();
    check(dark === "rgb(11, 13, 18)" && light === "rgb(244, 245, 248)", `dark ${dark}, light ${light}`);
    return `dark ${dark}, light ${light}`;
});

await done();
