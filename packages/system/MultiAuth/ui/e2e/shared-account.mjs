// "NEW SHARED ACCOUNT" ON A NODE, WALKED AS TWO PEOPLE WOULD: one engine a run (ENGINE=chromium|webkit), two people
// with a browser profile and a passkey each, who enter by the network's front page and do everything from Home.
//
// THE CHAIN is the keeper's (chain.mjs: a node with no test flag, its vault unlocked by the admin's passkey, every
// visitor signs in, sign-up open).
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  ONE and TWO sign up by passkey and are in Home (one passkey each, made at the vault's page)
//   2  ONE: Home's account menu has "＋ New shared account". "Shared accounts" is an app of the store that a new
//      person has not added: Home shows its page there, ONE press of "Add app" (one transaction), and Home goes on
//      to the page: one form, one primary action, ONE alone in it ("You"), "1 of 1"
//   3  ONE names it, adds TWO: the page asks for "2 of 2". ONE press of "Create shared account" is ONE transaction
//      and no passkey prompt. The page says it was made, with ONE in it and TWO "Invited", and "1 of 1": what it
//      needs NOW is never more than the people who are in it. The chain says the same (the accounts service: it
//      exists under auth-multi; the account's record, read as ONE: one member, one approval, TWO invited)
//   4  TWO, in a browser of their own, finds the invitation on the same page: the account, who is in it, who asked,
//      "Accept" and "Decline". ONE press of "Accept" is ONE transaction. TWO is then one of its people, and it
//      needs "2 of 2": ON TWO'S PAGE, IN THE RECORD, AND ON ONE'S PAGE, WHICH NOBODY TOUCHED (it is watched)
//   5  A CHANGE THAT BOTH MUST APPROVE: ONE proposes that the account be public. NO PAGE REACHED BY PRESSING MAKES A
//      PROPOSAL (that comes with acting as a shared account): it is asked of the plugin from ONE's page's own
//      document, one transaction of ONE's. It shows on TWO's page BY ITSELF, in the window, as a NOTICE: "Waiting
//      for approval", who proposed it, "1 of 2 approved", and ONE control, "Review". THIS PAGE TAKES NO APPROVAL:
//      no button of it says Approve, and the proposer's reason is quoted under their name, never the page's own
//      line. ONE press of "Review" is NO transaction and no passkey prompt: the dock shows the account's own page
//      at what waits in it (/#/<account>/waiting), where the proposal is listed as its service describes it, WITH
//      WHAT AN APPROVER MUST KNOW ("<account> would be public. ...") in the window ABOVE the card's buttons.
//      THE APPROVAL AND THE SEND ON THE ACCOUNT'S PAGE ARE NOT WALKED HERE, and nothing is held about them: they
//      are walked with acting as a shared account. Looking approved nothing (the chain: still 1 of 2). TWO goes
//      back to "New shared account" by the account menu; the notice is there again
//   6  A NAME THAT IS TAKEN is refused in the page's words and the form stays
//   7  AN INVITATION DECLINED: ONE makes a second shared account and invites TWO; TWO's page shows it by itself;
//      "Decline", one transaction; it is gone from TWO's page and TWO is no longer "Invited" on ONE's; the account
//      still has ONE alone and needs 1
//   8  SOMEBODY NOT INVITED CANNOT JOIN: asked of the plugin from the page's own document (no page offers the
//      press), and of the chain from the command line as another account: refused, and the people are who they were
//   9  AN INVITATION TAKEN BACK is gone for the person invited, by itself. NO PAGE OFFERS THAT PRESS (the service
//      has the action, `withdrawInvite`; no page and no call of the plugin sends it): the account that invited is
//      the command line's here, which makes a shared account, invites TWO, and takes the invitation back
//  10  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// A PRESS IS COUNTED: before each, the transactions the person's browser has pushed and the requests made of their
// passkey are noted, and the step says how many of each the press cost (`costs`). Any other number fails the step.
//
//   [ENGINE=webkit] [STOP=<step number>] [GO_ON=1] node shared-account.mjs
//
// (GO_ON=1: a failed step does not end the walk. For a run with faults planted in the service, where each fault is
// to be seen failing its own step.)
import { ROOT, handOff, pushAsProducer } from "./chain-lib.mjs";
import {
    ENGINE, T, accountMenu, addApp, askPlugin, check, closeBrowser, costs, counted, counts, frameOf, freeName, inView, note, notes, onePrimary, person, plainWords, press, reads, red, reds, refusedNames, shot,
    signUp, step, tally, type, until, words,
} from "./walk-lib.mjs"; // prettier-ignore

const APP = "auth-multi";
/** The level of a member that approves, as the service numbers it (auth_multi_core::APPROVE). */
const APPROVE = 3;
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
const producer = handOff().chain.producer;
let one, two;
try {
    const ONE = freeName("w1"), TWO = freeName("w2"), A = freeName("sa"), B = freeName("sb"), C = freeName("sc"); // prettier-ignore
    console.log(`the walk: ${ENGINE}; ${ONE} and ${TWO}; shared accounts ${A}, ${B}, and ${C} (the command line's) at https://home.${ROOT}`);
    one = await person("one", { width: 1280, height: 800 });
    two = await person("two", { width: 1280, height: 800 });
    /** ONE's page and TWO's page of "New shared account". Each is opened once and stays: what changes on it later came by itself. */
    let page1, page2;

    const text = async (scope, selector) => words(await scope.locator(selector).first().innerText());
    const names = (scope, selector, attribute) => scope.locator(selector).evaluateAll((all, attribute) => all.map((one) => one.getAttribute(attribute)), attribute);
    /** The account's record as the chain answers the person of `frame` (the plugin's read, which the account's own page draws from); null: not shown to them. */
    const recordOf = async (frame, account) => {
        const read = await askPlugin(frame, "record", { account });
        check(read.ok, `the record of ${account} could not be read: ${read.error}`);
        return read.value && { members: read.value.members.map((m) => `${m.account}:${m.level}`), invited: (read.value.invited ?? []).map((i) => `${i.account}:${i.level}:${i.by}`), needed: Number(read.value.approvals_needed), approvers: Number(read.value.approvers), control: Number(read.value.control_needed), public: read.value.public };
    };
    const same = (got, want) => JSON.stringify(got) === JSON.stringify(want);
    /** Home's account menu, "＋ New shared account", for somebody who has not added the app: the store's "Add app", then the page. */
    const openNew = async (p) => {
        const menu = await accountMenu(p);
        const row = menu.locator("#me-make-shared");
        await inView(p.page, row, 'the menu\'s row "New shared account"');
        check(words(await row.innerText()) === "＋ New shared account", `the row says "${words(await row.innerText())}"`);
        const before = counted(p);
        await press(p, p.page, p.page, "#panel-me.open #me-make-shared:visible", 'the account menu: "＋ New shared account"');
        const frame = await addApp(p, APP, '"New shared account"');
        await frame.locator("#new-shared #name").waitFor({ state: "visible", timeout: T });
        check(new URL(frame.url()).pathname === "/new.html", `the dock shows ${frame.url()}`);
        return { frame, cost: await costs(p, before, { pushes: 1 }, '"Add app"') };
    };

    /** Back to "New shared account" from another page of the app, as a person goes: the account menu's row (the app is theirs already). */
    const backToNew = async (p) => {
        await accountMenu(p);
        await press(p, p.page, p.page, "#panel-me.open #me-make-shared:visible", 'the account menu: "＋ New shared account"');
        const frame = await until('"New shared account" under the dock', async () => {
            const at = frameOf(p.page, APP);
            return at && new URL(at.url()).pathname === "/new.html" ? at : undefined;
        });
        await frame.locator("#new-shared #name").waitFor({ state: "visible", timeout: T });
        return frame;
    };

    await step(one, `1a. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));
    await step(two, `1b. ${TWO} signs up by passkey, in a browser of their own`, () => signUp(two, TWO));

    if (stopAt >= 2)
        await step(one, `2. ${ONE}: the account menu's "＋ New shared account"; "Add app" once; then the page: one form, one primary action, ${ONE} alone in it`, async () => {
            const opened = await openNew(one);
            page1 = opened.frame;
            check((await text(page1, "#new-shared h1")) === "New shared account", `the page's title is "${await text(page1, "#new-shared h1")}"`);
            check(same(await names(page1, "#people [data-person]", "data-person"), [ONE]), `the people are ${JSON.stringify(await names(page1, "#people [data-person]", "data-person"))}`);
            check((await text(page1, `#people [data-person="${ONE}"] .badge`)) === "You", "the person's own row is not marked");
            check((await text(page1, "#needed-count")) === "1 of 1", `it asks for "${await text(page1, "#needed-count")}"`);
            await onePrimary(page1, "#card", "create");
            check(await page1.locator("#create").isDisabled(), "Create shared account can be pressed with no name typed");
            await inView(one.page, page1.locator("#create"), "Create shared account");
            await plainWords(one, page1, "New shared account, the form");
            await shot(one, one.page, "2-form");
            return `"Add app": ${opened.cost}; then ${new URL(page1.url()).host}${new URL(page1.url()).pathname}: "${await text(page1, "#needed-title")} ${await text(page1, "#needed-count")}"`;
        });

    if (stopAt >= 3)
        await step(one, `3. named ${A}, ${TWO} added, "2 of 2" asked; ONE press of "Create shared account": one transaction; it has ${ONE} alone and needs 1 until ${TWO} accepts`, async () => {
            await type(one, one.page, page1, "#name", A, "New shared account: the name");
            await type(one, one.page, page1, "#add-person", TWO, "New shared account: add a person");
            await press(one, one.page, page1, "#add", "New shared account: Add");
            await page1.locator(`#people [data-person="${TWO}"]`).waitFor({ state: "visible", timeout: T });
            check(same(await names(page1, "#people [data-person]", "data-person"), [ONE, TWO]), `the people are ${JSON.stringify(await names(page1, "#people [data-person]", "data-person"))}`);
            // (Two people: the page asks for both, by itself. That is the "2 approvals" of this walk.)
            const asked = await text(page1, "#needed-count");
            check(asked === "2 of 2", `with two people the page asks for "${asked}"`);
            check((await page1.locator("#name").inputValue()) === A, `the field holds "${await page1.locator("#name").inputValue()}"`);
            check((await reads("accounts", "exists", { name: A })) === false, `${A} exists before it is made`);
            await onePrimary(page1, "#card", "create");
            const before = counted(one);
            await press(one, one.page, page1, "#create", "New shared account: Create shared account");
            await page1.locator("#created").waitFor({ state: "visible", timeout: T });
            const cost = await costs(one, before, { pushes: 1 }, "Create shared account");
            check((await text(page1, "#created h1")) === "Shared account created", `the page says "${await text(page1, "#created h1")}"`);
            check((await page1.locator("#created-row").getAttribute("data-account")) === A, "the page names another account as made");
            // WHAT IT NEEDS NOW IS NEVER MORE THAN WHO IS IN IT: asked 2 of 2, it stands at 1 of 1 with TWO invited.
            // (Read when the page's own watch has it: the row of "Your shared accounts" is no longer "Creating…".)
            await page1.locator(`#shared [data-group="${A}"][data-pending="false"]`).waitFor({ state: "visible", timeout: T });
            const said = { rule: await text(page1, "#created-row .chip.count"), in: await names(page1, "#created-row [data-face]", "data-face"), invited: await names(page1, "#created-row [data-invited]", "data-invited") };
            check(said.rule === "1 of 1" && same(said.in, [ONE]) && same(said.invited, [TWO]), `the page says of the account made: ${JSON.stringify(said)}`);
            check((await text(page1, `#created-row [data-invited="${TWO}"] .badge`)) === "Invited", `${TWO} is not marked "Invited"`);
            const listed = { rule: await text(page1, `#shared [data-group="${A}"] .chip.count`), in: await names(page1, `#shared [data-group="${A}"] [data-face]`, "data-face"), invited: await names(page1, `#shared [data-group="${A}"] [data-invited]`, "data-invited") };
            check(same(listed, said), `"Your shared accounts" says of it: ${JSON.stringify(listed)}`);
            await onePrimary(page1, "#card", "switch");
            await inView(one.page, page1.locator("#switch"), "Switch to it");
            // THE CHAIN, asked beside the page.
            const account = await reads("accounts", "getAccount", { name: A });
            check(account?.authService === APP, `the accounts service says of ${A}: ${JSON.stringify(account)}`);
            const record = await recordOf(page1, A);
            check(same(record, { members: [`${ONE}:approve`], invited: [`${TWO}:approve:${ONE}`], needed: 1, approvers: 1, control: 1, public: false }), `the record of ${A}, read as ${ONE}: ${JSON.stringify(record)}`);
            await plainWords(one, page1, "New shared account, made");
            await shot(one, one.page, "3-made");
            return `asked "${asked}"; ${cost}; the page: ${said.rule}, in it ${said.in.join(", ")}, invited ${said.invited.join(", ")}; the chain: auth service ${account.authService}; the record: needs ${record.needed} of ${record.approvers}, members ${record.members.join(", ")}`;
        });

    if (stopAt >= 4)
        await step(two, `4. ${TWO} finds the invitation, ONE press of "Accept": one transaction; ${TWO} is in it and it needs 2 of 2, on both pages and in the record`, async () => {
            const opened = await openNew(two);
            page2 = opened.frame;
            const invite = page2.locator(`#invites [data-invite="${A}"]`);
            await invite.waitFor({ state: "visible", timeout: T });
            check((await text(page2, "#invites h2")) === "Invitations", `the section is titled "${await text(page2, "#invites h2")}"`);
            const shown = { account: await text(invite, ".line .account-name"), rule: await text(invite, ".chip.count"), by: await text(invite, "small .account-name"), in: await names(invite, "[data-face]", "data-face") };
            check(same(shown, { account: `@${A}`, rule: "1 of 1", by: `@${ONE}`, in: [ONE] }), `the invitation says ${JSON.stringify(shown)}`);
            const accept = invite.locator(`button[aria-label="Accept @${A}"]`), decline = invite.locator(`button[aria-label="Decline @${A}"]`); // prettier-ignore
            check(words(await accept.innerText()) === "Accept" && words(await decline.innerText()) === "Decline", `its buttons say "${words(await accept.innerText())}" and "${words(await decline.innerText())}"`);
            await inView(two.page, accept, "Accept");
            await plainWords(two, page2, "New shared account, with an invitation");
            await shot(two, two.page, "4-invited");
            const before = counted(two);
            await press(two, two.page, page2, accept, `Invitations: Accept @${A}`);
            await page2.locator(`#shared [data-group="${A}"][data-pending="false"]`).waitFor({ state: "visible", timeout: T });
            await until(`the invitation of ${A} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            const cost = await costs(two, before, { pushes: 1 }, "Accept");
            const mine = { rule: await text(page2, `#shared [data-group="${A}"] .chip.count`), in: await names(page2, `#shared [data-group="${A}"] [data-face]`, "data-face"), invited: await names(page2, `#shared [data-group="${A}"] [data-invited]`, "data-invited") };
            check(same(mine, { rule: "2 of 2", in: [ONE, TWO], invited: [] }), `${TWO}'s page says of ${A}: ${JSON.stringify(mine)}`);
            // ONE'S PAGE, WHICH NOBODY TOUCHED: the same document, and it says so by itself.
            await until(`${ONE}'s page saying 2 of 2`, async () => (await text(page1, "#created-row .chip.count")) === "2 of 2");
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            const theirs = { rule: await text(page1, "#created-row .chip.count"), in: await names(page1, "#created-row [data-face]", "data-face"), invited: await names(page1, "#created-row [data-invited]", "data-invited") };
            check(same(theirs, mine), `${ONE}'s page says of ${A}: ${JSON.stringify(theirs)}`);
            check((await page1.locator("#not-live").count()) === 0 && (await page2.locator("#not-live").count()) === 0, 'a page says "Not live"');
            const record = await recordOf(page1, A);
            check(same(record, { members: [`${ONE}:approve`, `${TWO}:approve`], invited: [], needed: 2, approvers: 2, control: 2, public: false }), `the record of ${A}, read as ${ONE}: ${JSON.stringify(record)}`);
            await shot(two, two.page, "4-accepted");
            await shot(one, one.page, "4-accepted");
            return `"Add app": ${opened.cost}; the invitation: ${shown.account} ${shown.rule}, from ${shown.by}; Accept: ${cost}; both pages: ${mine.rule}, in it ${mine.in.join(", ")}; the record: needs ${record.needed} of ${record.approvers}, a change of its people ${record.control}`;
        });

    if (stopAt >= 5)
        await step(two, `5. a change both must approve: ${ONE} proposes that ${A} be public (asked of the plugin: no page reached by pressing proposes); ${TWO}'s page shows a notice of it by itself, with "Review" and no "Approve"; ONE press of "Review": no transaction; the account's own page shows it with what an approver must know, above its buttons`, async () => {
            const REASON = "Open the books for the audit";
            const MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
            const now = await askPlugin(page1, "record", { account: A });
            check(now.ok && now.value && now.value.public === false, `the record of ${A} before the change: ${JSON.stringify(now)}`);
            const proposing = counted(one);
            const proposed = await askPlugin(page1, "propose_set_record", { account: A, members: now.value.members.map((m) => ({ account: m.account, key_service: m.key_service ?? "", key: m.key ?? "", level: m.level, label: m.label ?? "" })), needed: now.value.approvals_needed, control: now.value.control_needed, public: true, lifetime: now.value.lifetime, reason: REASON }, ONE); // prettier-ignore
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            const id = Number(proposed.value);
            const proposal = await costs(one, proposing, { pushes: 1 }, "the proposal");
            // TWO'S PAGE, WHICH NOBODY TOUCHED: a notice of what waits comes by itself.
            const row = page2.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const notice = async (r) => {
                const quoted = r.locator("blockquote.said");
                return { what: await text(r, ".what"), line: await text(r, ".line small"), offers: await r.locator("button").evaluateAll((all) => all.map((b) => b.textContent.trim())), yours: await r.getAttribute("data-yours"), quoted: (await quoted.count()) ? { by: await quoted.getAttribute("data-said-by"), words: await text(quoted, "q"), under: await text(quoted, "cite") } : null };
            };
            const waits = await notice(row);
            // THE NOTICE: the page's own words are the same whatever was proposed; the reason is the proposer's, quoted under their name.
            check(same(waits, { what: "Waiting for approval", line: `@${ONE} · 1 of 2 approved`, offers: ["Review"], yours: "true", quoted: { by: ONE, words: REASON, under: `@${ONE}` } }), `${TWO}'s page says of what waits: ${JSON.stringify(waits)}`);
            // THIS PAGE TAKES NO APPROVAL: nothing on it that can be pressed says so.
            const approving = await page2.locator("button, a").evaluateAll((all) => all.map((b) => b.textContent.trim()).filter((said) => /approve/i.test(said)));
            check(approving.length === 0, `"New shared account" offers ${JSON.stringify(approving)}`);
            // (ONE made it: it is not theirs to approve, and theirs to look at.)
            const mine = page1.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await mine.waitFor({ state: "visible", timeout: T });
            const theirs = await notice(mine);
            check(same({ ...theirs, quoted: null }, { what: "Waiting for approval", line: `@${ONE} · 1 of 2 approved`, offers: ["Review"], yours: "false", quoted: null }), `${ONE}'s own page says of it: ${JSON.stringify(theirs)}`);
            const review = row.locator("button", { hasText: /^Review$/ });
            await inView(two.page, review, "Review");
            await plainWords(two, page2, "New shared account, with something waiting");
            await shot(two, two.page, "5-notice");
            // ONE PRESS OF "REVIEW": the dock shows the account's own page, at what waits in it. Nothing is sent.
            const before = counted(two);
            await press(two, two.page, page2, review, `Your shared accounts: Review what waits in @${A}`);
            const own = await until(`the page of ${A}, at what waits in it`, async () => {
                const frame = frameOf(two.page, APP);
                return frame && frame !== page2 && new URL(frame.url()).pathname === "/" && new URL(frame.url()).hash === `#/${A}/waiting` ? frame : undefined;
            });
            const card = own.locator(`[data-proposal="${id}"]`);
            await card.waitFor({ state: "visible", timeout: T });
            const cost = await costs(two, before, { pushes: 0 }, "Review");
            check(new URL(two.page.url()).pathname === `/@${APP}/` && new URL(two.page.url()).hash === `#/${A}/waiting`, `Home's address is ${two.page.url()}`);
            // THE ACCOUNT'S OWN PAGE: the proposal as its service describes it, and what an approver must know.
            // (What the card's buttons say and do is not held here: only that what an approver must know comes before them.)
            const shown = { title: await text(card, ".title"), from: await text(card, ".sub2"), cautions: (await card.locator("[data-caution] small").allInnerTexts()).map(words), offers: await card.locator(".acts button").evaluateAll((all) => all.map((b) => b.textContent.trim())) };
            check(shown.title === `Change who controls ${A}: 2 of 2, 2 listed, public`, `the proposal is titled "${shown.title}"`);
            check(shown.from.startsWith(`${A} · proposed by ${ONE} · `), `the card says "${shown.from}"`);
            check(same(shown.cautions, [`${A} would be public. ${MEANS}`]), `what an approver must know, as shown: ${JSON.stringify(shown.cautions)}`);
            // IN THE WINDOW, AND BEFORE ANYTHING THAT APPROVES: the caution is drawn above every button the card has under its title.
            const caution = await inView(two.page, card.locator("[data-caution]"), "what an approver must know");
            check(shown.offers.length > 0, "the card has no button under its title");
            const acts = await inView(two.page, card.locator(".acts"), "the card's buttons");
            check(caution.y + caution.height <= acts.y, `the caution (y ${Math.round(caution.y)} to ${Math.round(caution.y + caution.height)}) is not above the buttons (y ${Math.round(acts.y)})`);
            const lower = await card.locator("button").evaluateAll((all, top) => all.filter((b) => !b.classList.contains("card-top") && b.getBoundingClientRect().top < top).map((b) => b.textContent.trim()), await card.locator("[data-caution]").evaluate((c) => c.getBoundingClientRect().bottom));
            check(lower.length === 0, `buttons drawn before the caution: ${JSON.stringify(lower)}`);
            await plainWords(two, own, `the page of ${A}, Waiting`);
            await shot(two, two.page, "5-review");
            // NOTHING WAS APPROVED BY LOOKING.
            const read = await askPlugin(page1, "proposal", { id });
            check(read.ok && read.value, `proposal ${id} could not be read: ${JSON.stringify(read)}`);
            const has = { complete: read.value.complete, approvals: Number(read.value.approvals), by: read.value.approved.map((a) => a.member), left: read.value.can_still_approve };
            check(same(has, { complete: false, approvals: 1, by: [ONE], left: [TWO] }), `the chain says of proposal ${id}: ${JSON.stringify(has)}`);
            note(`[${ENGINE}]`, `step 5, THE APPROVAL AND THE SEND ON THE ACCOUNT'S PAGE ARE NOT WALKED HERE, and nothing is held about them: they are walked with acting as a shared account`);
            // BACK TO "NEW SHARED ACCOUNT", by the account menu: the notice is there again.
            page2 = await backToNew(two);
            const again = page2.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await again.waitFor({ state: "visible", timeout: T });
            check(same(await notice(again), waits), `back on "New shared account", the notice says ${JSON.stringify(await notice(again))}`);
            return `proposed by ${ONE}: ${proposal}; the notice: "${waits.what}", ${waits.line}, [${waits.offers.join(", ")}], quoted from @${waits.quoted.by}: "${waits.quoted.words}"; Review: ${cost}; ${new URL(own.url()).host}/${new URL(own.url()).hash}: "${shown.title}", "${shown.cautions[0].slice(0, 40)}…" in the window above the card's buttons; the chain: still 1 of 2`;
        });

    if (stopAt >= 6)
        await step(one, `6. a name that is taken (${A}) is refused in the page's words; the form stays with what was typed; nothing was made`, async () => {
            await press(one, one.page, page1, "#another", 'Shared account created: "＋ New shared account"');
            await page1.locator("#new-shared #name").waitFor({ state: "visible", timeout: T });
            await type(one, one.page, page1, "#name", A, "New shared account: the name, again");
            const before = counted(one);
            await press(one, one.page, page1, "#create", "New shared account: Create shared account");
            const problem = page1.locator("#new-shared #problem");
            await problem.waitFor({ state: "visible", timeout: T });
            const said = words(await problem.innerText());
            check(said === `The name ${A} is already taken. Choose another.`, `the page says "${said}"`);
            await inView(one.page, problem, "the refusal");
            check((await page1.locator("#created").count()) === 0, "the page says an account was made");
            check((await page1.locator("#name").inputValue()) === A, `the field holds "${await page1.locator("#name").inputValue()}" after the refusal`);
            await onePrimary(page1, "#card", "create");
            // (The chain itself refuses a name that exists: the press is one transaction, pushed and refused.)
            const cost = await costs(one, before, { pushes: 1, refused: 1 }, "Create shared account, for a name that is taken");
            const record = await recordOf(page1, A);
            check(same(record.members, [`${ONE}:approve`, `${TWO}:approve`]), `the people of ${A} after the refused press: ${JSON.stringify(record.members)}`);
            await shot(one, one.page, "6-taken");
            return `"${said}"; ${cost}`;
        });

    if (stopAt >= 7)
        await step(two, `7. an invitation declined: ${ONE} makes ${B} and invites ${TWO}; it shows on ${TWO}'s page by itself; "Decline", one transaction; it is gone, and ${B} has ${ONE} alone`, async () => {
            // (ONE's form is up from step 6, with the taken name in it: the name is replaced, TWO added.)
            await press(one, one.page, page1, "#name", "New shared account: the name");
            await one.page.keyboard.press(process.platform === "darwin" ? "Meta+A" : "Control+A");
            await one.page.keyboard.type(B, { delay: 10 });
            check((await page1.locator("#name").inputValue()) === B, `the field holds "${await page1.locator("#name").inputValue()}"`);
            await type(one, one.page, page1, "#add-person", TWO, "New shared account: add a person");
            await press(one, one.page, page1, "#add", "New shared account: Add");
            await page1.locator(`#people [data-person="${TWO}"]`).waitFor({ state: "visible", timeout: T });
            const made = counted(one);
            await press(one, one.page, page1, "#create", "New shared account: Create shared account");
            await page1.locator(`#created-row[data-account="${B}"]`).waitFor({ state: "visible", timeout: T });
            const making = await costs(one, made, { pushes: 1 }, "Create shared account");
            // TWO'S PAGE, WHICH NOBODY TOUCHED: the invitation comes by itself.
            const invite = page2.locator(`#invites [data-invite="${B}"]`);
            await invite.waitFor({ state: "visible", timeout: T });
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            await until(`${ONE}'s page showing ${TWO} invited to ${B}`, async () => same(await names(page1, `#shared [data-group="${B}"] [data-invited]`, "data-invited"), [TWO]));
            const decline = invite.locator(`button[aria-label="Decline @${B}"]`);
            await inView(two.page, decline, "Decline");
            const before = counted(two);
            await press(two, two.page, page2, decline, `Invitations: Decline @${B}`);
            await until(`the invitation of ${B} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            const cost = await costs(two, before, { pushes: 1 }, "Decline");
            check((await page2.locator(`#shared [data-group="${B}"]`).count()) === 0, `${B} is among ${TWO}'s shared accounts`);
            check((await page2.locator("#invites [data-invite]").count()) === 0, `${TWO}'s page still shows an invitation: ${JSON.stringify(await names(page2, "#invites [data-invite]", "data-invite"))}`);
            // ON ONE'S PAGE TWO IS NO LONGER "INVITED", by itself; the account is as it was made.
            await until(`${TWO} no longer invited on ${ONE}'s page`, async () => (await page1.locator(`#shared [data-group="${B}"] [data-invited]`).count()) === 0);
            const theirs = { rule: await text(page1, `#shared [data-group="${B}"] .chip.count`), in: await names(page1, `#shared [data-group="${B}"] [data-face]`, "data-face") };
            check(same(theirs, { rule: "1 of 1", in: [ONE] }), `${ONE}'s page says of ${B}: ${JSON.stringify(theirs)}`);
            const record = await recordOf(page1, B);
            check(same(record, { members: [`${ONE}:approve`], invited: [], needed: 1, approvers: 1, control: 1, public: false }), `the record of ${B}, read as ${ONE}: ${JSON.stringify(record)}`);
            await shot(two, two.page, "7-declined");
            return `${ONE} made ${B}: ${making}; Decline: ${cost}; ${TWO}'s page shows no invitation; ${ONE}'s page: ${B} ${theirs.rule}, in it ${theirs.in.join(", ")}, nobody invited`;
        });

    if (stopAt >= 8)
        await step(two, `8. somebody not invited cannot join: ${TWO} asks for ${B} (declined), and the command line's account asks for ${A} (never invited): refused, the people are who they were`, async () => {
            // NO PAGE OFFERS THIS PRESS (an invitation that is not there has no "Accept"): the plugin is asked from the
            // page's own document, as the page's hooks ask it.
            const before = counted(two);
            const asked = await askPlugin(page2, "accept_invite", { account: B }, TWO);
            check(!asked.ok, `${TWO} was let into ${B}, with no invitation`);
            check(/no such invite/.test(asked.error), `the refusal says "${asked.error}"`);
            const cost = await costs(two, before, { pushes: 1, refused: 1 }, "accept_invite with no invitation");
            const record = await recordOf(page1, B);
            check(same(record.members, [`${ONE}:approve`]) && record.needed === 1, `the record of ${B} after it: ${JSON.stringify(record)}`);
            check((await page2.locator(`#shared [data-group="${B}"]`).count()) === 0, `${B} is among ${TWO}'s shared accounts`);
            // THE CHAIN, asked directly, as an account nobody invited.
            const direct = await pushAsProducer([{ sender: producer, service: APP, method: "acceptInvite", data: { account: A } }]);
            check(direct.code !== 0 && /no such invite/.test(direct.said), `the chain took acceptInvite(${A}) from ${producer}: ${words(direct.said).slice(-300)}`);
            const after = await recordOf(page1, A);
            check(same(after.members, [`${ONE}:approve`, `${TWO}:approve`]) && after.needed === 2, `the record of ${A} after it: ${JSON.stringify(after)}`);
            return `${TWO}, of ${B}: "${asked.error}" (${cost}); ${producer}, of ${A}, from the command line: refused, "no such invite"; ${B}: ${record.members.join(", ")}; ${A}: ${after.members.join(", ")}`;
        });

    if (stopAt >= 9)
        await step(two, `9. an invitation taken back is gone for the person invited, by itself (no page offers the press: ${producer}, from the command line, makes ${C}, invites ${TWO}, takes it back)`, async () => {
            const made = await pushAsProducer([{ sender: producer, service: APP, method: "newAccount", data: { name: C, needed: 1, control: 1, invited: [{ person: TWO, level: APPROVE }] } }]);
            check(made.code === 0, `${producer} could not make ${C}: ${words(made.said).slice(-300)}`);
            const invite = page2.locator(`#invites [data-invite="${C}"]`);
            await invite.waitFor({ state: "visible", timeout: T });
            const shown = { account: await text(invite, ".line .account-name"), by: await text(invite, "small .account-name") };
            check(same(shown, { account: `@${C}`, by: `@${producer}` }), `the invitation says ${JSON.stringify(shown)}`);
            await inView(two.page, invite.locator(`button[aria-label="Accept @${C}"]`), "Accept");
            const before = counted(two);
            // (Somebody else cannot take it back: ONE did not make this invitation, and is not the account.)
            const taken = await pushAsProducer([{ sender: producer, service: APP, method: "withdrawInvite", data: { account: C, person: TWO } }]);
            check(taken.code === 0, `${producer} could not take the invitation back: ${words(taken.said).slice(-300)}`);
            await until(`the invitation of ${C} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            check((await page2.locator("#invites [data-invite]").count()) === 0 && (await page2.locator("#invites h2").count()) === 0, `${TWO}'s page still shows invitations: ${JSON.stringify(await names(page2, "#invites [data-invite]", "data-invite"))}`);
            check((await page2.locator(`#shared [data-group="${C}"]`).count()) === 0, `${C} is among ${TWO}'s shared accounts`);
            // WHAT WAS TAKEN BACK CANNOT BE ACCEPTED.
            const asked = await askPlugin(page2, "accept_invite", { account: C }, TWO);
            check(!asked.ok && /no such invite/.test(asked.error), `${TWO} accepting what was taken back: ${JSON.stringify(asked)}`);
            const level = await reads(APP, "mayAct", { role: C, person: TWO });
            check(level === 0, `the chain says ${TWO} may act as ${C} at level ${JSON.stringify(level)}`);
            const cost = await costs(two, before, { pushes: 1, refused: 1 }, "the invitation taken back, then asked for");
            await shot(two, two.page, "9-withdrawn");
            return `shown: ${shown.account} from ${shown.by}; taken back: gone from ${TWO}'s page by itself; accepting it then: "${asked.error}" (${cost}); the chain: ${TWO} may not act as ${C}`;
        });
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    for (const p of [one, two]) if (p?.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    const cost = [];
    for (const p of [one, two]) if (p) cost.push(await tally(p).catch((e) => `${p.label}: not counted: ${e?.message ?? e}`));
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 10. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const c of cost) console.log(`cost [${ENGINE}] ${c}`);
    console.log(`shared-account walk ${ENGINE}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
