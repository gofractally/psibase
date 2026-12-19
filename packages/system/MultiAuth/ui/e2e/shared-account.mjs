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
//   5  A CHANGE THAT BOTH MUST APPROVE: ONE proposes that the account's proposals stay open an hour longer. NO PAGE
//      REACHED BY PRESSING MAKES A PROPOSAL (that comes with acting as a shared account): it is asked of the plugin
//      from ONE's page's own document, one transaction of ONE's. It waits on TWO's page BY ITSELF, in the window,
//      with who proposed it and "1 of 2 approved"; ONE's own row offers no "Approve" (a proposal carries its maker's
//      approval). ONE press of "Approve" by TWO is ONE transaction; both pages say "2 of 2 approved"; the chain says
//      the proposal has the approvals it needs, and the record is as it was: approving sends nothing.
//      THE SEND IS NOT WALKED: this page offers none, and the account's own send (`sendPreApproved`: unsigned, paid
//      by the account) pushed from the command line was refused on this chain: an account just made "has
//      insufficient resource balance", and nothing in these pages gives it any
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
        await step(two, `5. a change both must approve: ${ONE} proposes one for ${A} (asked of the plugin: no page reached by pressing proposes); it waits on ${TWO}'s page by itself; ONE press of "Approve": one transaction; both pages and the chain say it has its 2 of 2; nothing is sent by approving`, async () => {
            const REASON = "One more hour to approve";
            const now = await askPlugin(page1, "record", { account: A });
            check(now.ok && now.value && now.value.lifetime > 0, `the record of ${A} before the change: ${JSON.stringify(now)}`);
            const proposing = counted(one);
            const proposed = await askPlugin(page1, "propose_set_record", { account: A, members: now.value.members.map((m) => ({ account: m.account, key_service: m.key_service ?? "", key: m.key ?? "", level: m.level, label: m.label ?? "" })), needed: now.value.approvals_needed, control: now.value.control_needed, public: now.value.public, lifetime: now.value.lifetime + 3600, reason: REASON }, ONE); // prettier-ignore
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            const id = Number(proposed.value);
            const proposal = await costs(one, proposing, { pushes: 1 }, "the proposal");
            // TWO'S PAGE, WHICH NOBODY TOUCHED: what waits for them comes by itself.
            const row = page2.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const state = async (r) => ({ what: await text(r, ".what"), by: await text(r, ".line small .account-name"), said: words(await r.locator(".line small").first().innerText()).replace(/^.* · /, ""), offers: await r.locator("button").evaluateAll((all) => all.map((b) => b.textContent.trim())) });
            const waits = await state(row);
            check(same(waits, { what: REASON, by: `@${ONE}`, said: "1 of 2 approved", offers: ["Approve"] }), `${TWO}'s page says of what waits: ${JSON.stringify(waits)}`);
            // (ONE made it: their approval is in it, and their row asks nothing of them.)
            const mine = page1.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await mine.waitFor({ state: "visible", timeout: T });
            await until(`${ONE}'s own row asking nothing of them`, async () => same((await state(mine)).offers, []));
            const approve = row.locator("button", { hasText: /^Approve$/ });
            await inView(two.page, approve, "Approve");
            await plainWords(two, page2, "New shared account, with something waiting");
            await shot(two, two.page, "5-waiting");
            const before = counted(two);
            await press(two, two.page, page2, approve, `Your shared accounts: Approve "${REASON}"`);
            await until(`"2 of 2 approved" on both pages`, async () => (await row.getAttribute("data-pending")) === "false" && (await state(row)).said === "2 of 2 approved" && (await state(mine)).said === "2 of 2 approved");
            const cost = await costs(two, before, { pushes: 1 }, "Approve");
            check(same((await state(row)).offers, []), `after approving, ${TWO}'s row still offers ${JSON.stringify((await state(row)).offers)}`);
            // THE CHAIN, asked beside the pages: the proposal has what it needs, both approved it, nobody is left to.
            const read = await askPlugin(page1, "proposal", { id });
            check(read.ok && read.value, `proposal ${id} could not be read: ${JSON.stringify(read)}`);
            const has = { complete: read.value.complete, approvals: Number(read.value.approvals), needed: Number(read.value.approvals_needed), by: read.value.approved.map((a) => a.member).sort(), left: read.value.can_still_approve };
            check(same(has, { complete: true, approvals: 2, needed: 2, by: [ONE, TWO].sort(), left: [] }), `the chain says of proposal ${id}: ${JSON.stringify(has)}`);
            // APPROVING SENDS NOTHING: the account is as it was until its send goes out.
            const after = await askPlugin(page1, "record", { account: A });
            check(after.ok && after.value.lifetime === now.value.lifetime && Number(after.value.changes) === Number(now.value.changes), `the record of ${A} changed with nothing sent: ${JSON.stringify(after)}`);
            note(`[${ENGINE}]`, `step 5, THE SEND IS NOT WALKED: "New shared account" offers none, and the account's own send, from the command line, is refused on this chain ("${A} has insufficient resource balance": an account just made has nothing to pay for it)`);
            await shot(two, two.page, "5-approved");
            return `proposed by ${ONE}: ${proposal}; on ${TWO}'s page: "${waits.what}", ${waits.by}, ${waits.said}; Approve: ${cost}; both pages then: 2 of 2 approved; the chain: complete, approved by ${has.by.join(" and ")}; the record as it was`;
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
