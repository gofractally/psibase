// "NEW SHARED ACCOUNT" ON A NODE, WALKED AS TWO PEOPLE WOULD: one engine a run (ENGINE=chromium|webkit), two people
// with a browser profile and a passkey each, who enter by the network's front page and do everything from Home.
//
// THE CHAIN is the keeper's (chain.mjs: a node with no test flag, its vault unlocked by the admin's passkey, every
// visitor signs in, sign-up open).
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  ONE and TWO sign up by passkey and are in Home (one passkey each, made at the vault's page)
//   2  ONE: Home's account menu has "＋ New shared account". ONE press of that row and THE PAGE IS UNDER THE DOCK
//      (/new.html): no transaction, no passkey prompt. "Shared accounts" is an app of the store that a new person
//      has not added, AND IS NOT ASKED TO ADD: the row is Home's own, and Home frames its page where the chain says
//      the producers speak for the app's account (Home's README, decision 46). So no page of the App Store comes
//      up on the way, nothing says "Add app", and the dock says no line of its own. Then the page: one form, one
//      primary action, ONE alone in it ("You"), "1 of 1"
//   3  ONE names it, adds TWO: the page asks for "2 of 2". ONE press of "Create shared account" is ONE transaction
//      and no passkey prompt. The page says it was made, with ONE in it and TWO "Invited", and "1 of 1": what it
//      needs NOW is never more than the people who are in it. The chain says the same (the accounts service: it
//      exists under auth-multi; the account's record, read as ONE: one member, one approval, TWO invited)
//   4  TWO, in a browser of their own, opens the same page the same way (one press, nothing added) and finds the
//      invitation on it: the account, who is in it, who asked,
//      "Accept" and "Decline". ONE press of "Accept" is ONE transaction. TWO is then one of its people, and it
//      needs "2 of 2": ON TWO'S PAGE, IN THE RECORD, AND ON ONE'S PAGE, WHICH NOBODY TOUCHED (it is watched)
//   5  A CHANGE THAT THREE MUST APPROVE, AND TWO'S APPROVAL OF IT, which is not the last.
//      5a the command line's account makes a third shared account and invites ONE and TWO; both accept: 3 of 3
//      5b ONE proposes that it be public. NO PAGE REACHED BY PRESSING MAKES A PROPOSAL (that comes with acting as a
//         shared account): it is asked of the plugin from ONE's page's own document, one transaction of ONE's. It
//         shows on TWO's page BY ITSELF, in the window, as a NOTICE: "Waiting for approval", who proposed it,
//         "1 of 3 approved", and ONE control, "Review". THAT PAGE TAKES NO APPROVAL: no button of it says
//         Approve, and the proposer's reason is quoted under their name. ONE press of "Review" is NO transaction
//         and no passkey prompt: the dock shows THE PROPOSAL'S OWN PAGE on the account's page
//         (/#/<account>/waiting/<proposal>), which says IN FULL what it would do, read here from the page: every
//         person at their level (the chain's own people), how many are keys, what a send and a change of control
//         would need, public "Yes" with "Now: No" beside it, how long proposals stay open; the reason quoted as
//         ONE's, in no line of the page's own. WHAT PUBLIC OPENS AND THE APPROVING CONTROLS ARE IN THE WINDOW
//         (1280x800) without scrolling, the caution above "Approve". ONE press of "Approve" is ONE transaction and
//         no passkey prompt; the page says "Approved. 2 of 3 have approved."; the chain says 2 of 3, not complete
//      5c the same once more in a phone's window (390x844), for a second proposal that also changes how long
//         proposals stay open: the changed figure with what it is now, and the controls in the window
//      THE SEND OF WHAT IS APPROVED: THE ACCOUNT PAYS FIRST, A MEMBER PAYS ONLY BY THE PAGE'S OFFER
//      (gofractally/psibase#2711). The first shared account (step 3: made on the page, and NOBODY GAVE IT FUEL; this
//      chain bills) needs 2 of 2 throughout. Each proposal changes how long its proposals stay open (asked of the
//      plugin from the proposer's page's own document, as in 5b), so that what a send did is read from the chain.
//      A PERSON'S BROWSER PUSHES TWO KINDS OF TRANSACTION HERE, and both are counted as its pushes: the person's
//      own, which their key signs, and the account's own send, which carries no key and which the account is billed
//      for. No press here asks the passkey.
//      5d THE LAST APPROVAL MEETS THE OFFER. ONE proposes; TWO's notice, "Review"; the proposal's page offers
//         "Reject" and "Approve and send", says "Sending uses the fuel of <account>." and nothing of TWO's fuel.
//         ONE press of "Approve and send": TWO's approval (applied) and the account's own send (REFUSED BY THE
//         NODE: the account cannot pay; the node's answer is printed as it came). The page shows the offer, a sheet
//         in the window: "@<account> is out of fuel" / "Approved. 2 of 2 have approved. Not sent." / "Pay for
//         sending it from @TWO, including the space it uses?" with "Not now" and "Pay from TWO". Nothing of TWO's
//         was sent for the send yet; the chain has it approved, open, and nothing changed. ONE press of "Pay from
//         TWO": ONE transaction, TWO's own; "Sent. Paid from @TWO."; closed as executed BY TWO, and what it
//         proposed is so
//      5e "NOT NOW", THEN "SEND NOW" BY THE OTHER PERSON. ONE proposes; TWO presses "Approve and send" (the
//         approval applied, the account's send refused), then "Not now": NO transaction; the page says "Approved.
//         2 of 2 have approved. Not sent: @<account> is out of fuel." and offers "Send now" alone. The command
//         line's account, no member, asks the chain to send it as itself: refused ("only a member who may propose
//         or approve may send"). ONE, on a page nobody loaded again, has the notice by itself; "Review"; ONE's page
//         offers "Withdraw" (ONE proposed it) and "Send now". ONE press of "Send now": the ACCOUNT'S send again
//         (refused: it has no fuel still), and the same sheet, for ONE: "Pay for sending it from @ONE, including
//         the space it uses?". ONE press of "Pay from ONE": one transaction of ONE's; "Sent. Paid from @ONE.";
//         closed as executed BY ONE
//      5e2 WHOSE DISK THE SEND'S SPACE IS. Whoever pays for a transaction pays for what its actions store, and that
//         space is then theirs: it does not come back to them when the account removes the rows. THE ACCOUNT'S
//         ACTION HERE WRITES ROWS: it invites three accounts (SET-UP, not walked: the command line's account makes
//         two more shared accounts to be invited). The account has no fuel and never had disk of its own. ONE
//         proposes; TWO presses "Approve and send" (the approval applied, the account's send refused), then "Not
//         now". TWO opens Resources (Home's account menu, its row "Fuel") and reads "Disk in use" and the list of
//         what each transaction did to their disk; goes back by the account menu: THE NOTICE IS BEFORE THE FORM, ITS
//         "REVIEW" IN THE WINDOW AS THE PAGE OPENS, in a phone's window (390x844) and in a desk's (1280x800), with
//         nothing scrolled: it has its approvals and is TWO's to send, and what waits for the person's own press
//         comes first (as what was TWO's to approve did in 5b). "Review", "Send now" (the account's send
//         again, refused), "Pay from TWO": ONE transaction of TWO's, THE ONLY ONE OF TWO'S BETWEEN THE TWO
//         READINGS. On Resources again, which nobody loaded: the list has ONE more line, that
//         transaction's, and it says what it stored and removed and what of it was a use of TWO's disk (THE NET OF
//         THE ONE ACTION: the proposal's own row leaves in it); "Disk in use" is higher by that. The three are
//         invited; closed as executed BY TWO. THE ACCOUNT'S OWN DISK IS NOT READ: nobody signs in as the account,
//         and no page shows it to its people
//      5f THE ACCOUNT HAS FUEL (SET-UP, not walked: the command line's account buys fuel for it, as anybody may
//         for any account). ONE proposes; TWO presses "Approve and send": TWO's approval and the account's own
//         send, BOTH APPLIED, no passkey prompt; "Approved and sent."; NO SHEET, nothing offered, nothing asked;
//         closed as executed with NOBODY NAMED: the account's own send is recorded as it always was (a person is
//         named only where a person sent it and paid)
//      5g "NOT SENT", AND WHY: A SEND THE CHAIN REFUSES FOR ANOTHER REASON (the account has fuel). ONE proposes
//         that the account invite a name that no account has (the service asks the chain for it when the
//         invitation is made, which is at the send). TWO presses "Approve and send": the approval applied, the
//         account's send refused; NO SHEET; the page says "Approved. 2 of 2 have approved. Not sent: " and the
//         chain's reason, and offers "Send now". ONE press of "Send now": the account's send, refused again; "Not
//         sent: " and the reason; "Send now" stays. ONE then withdraws it (asked of the plugin)
//      THE FUEL ITSELF IS NOT READ HERE (an account's fuel is told to that account alone): who is billed for which
//      send is the service's billing test, and 5e2 reads what the payer's own Resources page says of their disk. A
//      SEND REFUSED BECAUSE THE PROPOSAL RAN OUT between the approval and the press is not walked (the page offers
//      no press for a proposal it knows has run out; a press in the seconds before it knows would be a race, not a
//      walk): the service's tests hold that refusal, the page's that it is said.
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
    ENGINE, T, accountMenu, askPlugin, check, closeBrowser, costs, counted, counts, frameOf, freeName, fromAccountMenu, homeState, inView, notes, onePrimary, person, plainWords, press, reads, red, reds,
    refusedNames, shot, signUp, step, tally, type, until, words,
} from "./walk-lib.mjs"; // prettier-ignore

const APP = "auth-multi";
/** The level of a member that approves, as the service numbers it (auth_multi_core::APPROVE). */
const APPROVE = 3;
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
const producer = handOff().chain.producer;
let one, two;
try {
    const ONE = freeName("w1"), TWO = freeName("w2"), A = freeName("sa"), B = freeName("sb"), C = freeName("sc"), D = freeName("sd"), E = freeName("se"), F = freeName("sf"), GHOST = freeName("gh"); // prettier-ignore
    console.log(`the walk: ${ENGINE}; ${ONE} and ${TWO}; shared accounts ${A}, ${B}, and ${C}, ${D}, ${E} and ${F} (the command line's) at https://home.${ROOT}`);
    one = await person("one", { width: 1280, height: 800 });
    two = await person("two", { width: 1280, height: 800 });
    /** ONE's page and TWO's page of "New shared account". Each is opened once and stays: what changes on it later came by itself. */
    let page1, page2;

    const text = async (scope, selector) => words(await scope.locator(selector).first().innerText());
    const names = (scope, selector, attribute) => scope.locator(selector).evaluateAll((all, attribute) => all.map((one) => one.getAttribute(attribute)), attribute);
    /** The same, sorted: for people a page draws from the chain's list (the form's own rows keep the order they were added in). */
    const people = async (scope, selector, attribute) => sorted(await names(scope, selector, attribute));
    /** The account's record as the chain answers the person of `frame` (the plugin's read, which the account's own page draws from); null: not shown to them. */
    const recordOf = async (frame, account) => {
        const read = await askPlugin(frame, "record", { account });
        check(read.ok, `the record of ${account} could not be read: ${read.error}`);
        return read.value && { members: sorted(read.value.members.map((m) => `${m.account}:${m.level}`)), invited: sorted((read.value.invited ?? []).map((i) => `${i.account}:${i.level}:${i.by}`)), needed: Number(read.value.approvals_needed), approvers: Number(read.value.approvers), control: Number(read.value.control_needed), public: read.value.public };
    };
    const same = (got, want) => JSON.stringify(got) === JSON.stringify(want);
    /**
     * PEOPLE THAT COME BACK FROM THE CHAIN AS A LIST (a record's members and invited, who approved, the faces a
     * page draws from them) are compared SORTED, both sides by the same key: the chain's own order is by account
     * number, which is not the alphabet's, and nothing here holds an order.
     */
    const sorted = (list) => [...list].sort();
    /**
     * Home's account menu, "＋ New shared account", for somebody who has NOT added the app: ONE press, and the page is
     * under the dock. NOTHING ELSE IS PRESSED AND NOTHING IS SENT: no page of the App Store on the way (nothing before
     * this in the walk opens the store, so no frame of it exists in the person's window), no "Add app", no line of
     * the dock's own (the one over the store's page, or the plain one), no transaction, no passkey prompt.
     */
    const openNew = async (p) => {
        const menu = await accountMenu(p);
        const row = menu.locator("#me-make-shared");
        // (THE ROW IS THERE ONCE THE CHAIN HAS SAID WHERE ITS SERVICE'S ACCOUNT STANDS, which Home asks when it starts
        // as the person: it is waited for until it is drawn, and looked at only then. No pause.)
        await row.waitFor({ state: "visible", timeout: T });
        await inView(p.page, row, 'the menu\'s row "New shared account"');
        check(words(await row.innerText()) === "＋ New shared account", `the row says "${words(await row.innerText())}"`);
        const before = counted(p);
        await press(p, p.page, p.page, "#panel-me.open #me-make-shared:visible", 'the account menu: "＋ New shared account"');
        // WHAT HOME PUTS IN FRONT AT THE PRESS: the app's own page. (The App Store's page of it, where the person
        // was asked to add the app first, is the fault this holds: gofractally/psibase#2765.)
        const front = await until(`"New shared account" in front, or the App Store's page of ${APP}`, async () => {
            const active = (await homeState(p.page)).active;
            return active === APP || active === "appstore" ? active : undefined;
        });
        check(front === APP, `the press on Home's own row brought up the App Store's page of ${APP}, not the page it offers: "${words(await p.page.locator("#carried").innerText().catch(() => ""))}"`);
        const frame = await until('"New shared account" under the dock', async () => {
            const at = frameOf(p.page, APP);
            return at && new URL(at.url()).pathname === "/new.html" ? at : undefined;
        });
        await frame.locator("#new-shared #handle").waitFor({ state: "visible", timeout: T });
        check(new URL(frame.url()).pathname === "/new.html", `the dock shows ${frame.url()}`);
        check(!frameOf(p.page, "appstore"), `a page of the App Store was shown on the way to "New shared account"`);
        // (The dock's two lines: the one over the store's page, with its "Not now", and the plain one for an address it frames nothing for.)
        const lines = p.page.locator('#carried button[data-do="carried-no"], #stray');
        check((await lines.count()) === 0, `the dock says a line of its own with the page: "${words((await p.page.locator("#carried, #stray").allInnerTexts()).join(" "))}"`);
        return { frame, cost: await costs(p, before, { pushes: 0 }, 'the row "＋ New shared account"') };
    };

    /** Back to "New shared account" from another page of the app, as a person goes: the account menu's row (the app is not in their list, and need not be: Home frames it as in step 2). */
    const backToNew = async (p) => {
        await accountMenu(p);
        await press(p, p.page, p.page, "#panel-me.open #me-make-shared:visible", 'the account menu: "＋ New shared account"');
        const frame = await until('"New shared account" under the dock', async () => {
            const at = frameOf(p.page, APP);
            return at && new URL(at.url()).pathname === "/new.html" ? at : undefined;
        });
        await frame.locator("#new-shared #handle").waitFor({ state: "visible", timeout: T });
        return frame;
    };

    await step(one, `1a. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));
    await step(two, `1b. ${TWO} signs up by passkey, in a browser of their own`, () => signUp(two, TWO));

    if (stopAt >= 2)
        await step(one, `2. ${ONE}: ONE press of the account menu's "＋ New shared account" and the page is under the dock: no transaction, no page of the App Store, no "Add app"; one form, one primary action, ${ONE} alone in it`, async () => {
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
            return `the row, one press: ${opened.cost}, no page of the App Store, no line of the dock's; ${new URL(page1.url()).host}${new URL(page1.url()).pathname}: "${await text(page1, "#needed-title")} ${await text(page1, "#needed-count")}"`;
        });

    if (stopAt >= 3)
        await step(one, `3. named ${A}, ${TWO} added, "2 of 2" asked; ONE press of "Create shared account": one transaction; it has ${ONE} alone and needs 1 until ${TWO} accepts`, async () => {
            await type(one, one.page, page1, "#handle", A, "New shared account: the name");
            await type(one, one.page, page1, "#add-person", TWO, "New shared account: add a person");
            await press(one, one.page, page1, "#add", "New shared account: Add");
            await page1.locator(`#people [data-person="${TWO}"]`).waitFor({ state: "visible", timeout: T });
            check(same(await names(page1, "#people [data-person]", "data-person"), [ONE, TWO]), `the people are ${JSON.stringify(await names(page1, "#people [data-person]", "data-person"))}`);
            // (Two people: the page asks for both, by itself. That is the "2 approvals" of this walk.)
            const asked = await text(page1, "#needed-count");
            check(asked === "2 of 2", `with two people the page asks for "${asked}"`);
            check((await page1.locator("#handle").inputValue()) === A, `the field holds "${await page1.locator("#handle").inputValue()}"`);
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
            const said = { rule: await text(page1, "#created-row .chip.count"), in: await people(page1, "#created-row [data-face]", "data-face"), invited: await people(page1, "#created-row [data-invited]", "data-invited") };
            check(said.rule === "1 of 1" && same(said.in, [ONE]) && same(said.invited, [TWO]), `the page says of the account made: ${JSON.stringify(said)}`);
            check((await text(page1, `#created-row [data-invited="${TWO}"] .badge`)) === "Invited", `${TWO} is not marked "Invited"`);
            const listed = { rule: await text(page1, `#shared [data-group="${A}"] .chip.count`), in: await people(page1, `#shared [data-group="${A}"] [data-face]`, "data-face"), invited: await people(page1, `#shared [data-group="${A}"] [data-invited]`, "data-invited") };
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
            const shown = { account: await text(invite, ".line .account-name"), rule: await text(invite, ".chip.count"), by: await text(invite, "small .account-name"), in: await people(invite, "[data-face]", "data-face") };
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
            const mine = { rule: await text(page2, `#shared [data-group="${A}"] .chip.count`), in: await people(page2, `#shared [data-group="${A}"] [data-face]`, "data-face"), invited: await people(page2, `#shared [data-group="${A}"] [data-invited]`, "data-invited") };
            check(same(mine, { rule: "2 of 2", in: sorted([ONE, TWO]), invited: [] }), `${TWO}'s page says of ${A}: ${JSON.stringify(mine)}`);
            // ONE'S PAGE, WHICH NOBODY TOUCHED: the same document, and it says so by itself.
            await until(`${ONE}'s page saying 2 of 2`, async () => (await text(page1, "#created-row .chip.count")) === "2 of 2");
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            const theirs = { rule: await text(page1, "#created-row .chip.count"), in: await people(page1, "#created-row [data-face]", "data-face"), invited: await people(page1, "#created-row [data-invited]", "data-invited") };
            check(same(theirs, mine), `${ONE}'s page says of ${A}: ${JSON.stringify(theirs)}`);
            check((await page1.locator("#not-live").count()) === 0 && (await page2.locator("#not-live").count()) === 0, 'a page says "Not live"');
            const record = await recordOf(page1, A);
            check(same(record, { members: sorted([`${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 2, approvers: 2, control: 2, public: false }), `the record of ${A}, read as ${ONE}: ${JSON.stringify(record)}`);
            await shot(two, two.page, "4-accepted");
            await shot(one, one.page, "4-accepted");
            return `the row, one press: ${opened.cost}, no page of the App Store; the invitation: ${shown.account} ${shown.rule}, from ${shown.by}; Accept: ${cost}; both pages: ${mine.rule}, in it ${mine.in.join(", ")}; the record: needs ${record.needed} of ${record.approvers}, a change of its people ${record.control}`;
        });

    if (stopAt >= 5) {
        // AN ACCOUNT WHERE TWO'S APPROVAL IS NOT THE LAST: three people, all three needed. The third is the command
        // line's account, which makes it and invites ONE and TWO (as in step 9: no page here makes an account for
        // somebody else's hand).
        const REASON = "Open the books for the audit";
        const MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
        const LEVEL = { view: "View", propose: "Propose", approve: "Approve" };
        const days = (seconds) => {
            check(seconds > 0 && seconds % 86400 === 0, `proposals of ${D} stay open ${seconds} s: the walk words whole days only`);
            return `${seconds / 86400} day${seconds === 86400 ? "" : "s"}`;
        };
        const notice = async (r) => {
            const quoted = r.locator("blockquote.said");
            return { what: await text(r, ".what"), line: await text(r, ".line small"), offers: await r.locator("button").evaluateAll((all) => all.map((b) => b.textContent.trim())), yours: await r.getAttribute("data-yours"), quoted: (await quoted.count()) ? { by: await quoted.getAttribute("data-said-by"), words: await text(quoted, "q"), under: await text(quoted, "cite") } : null };
        };
        /** WHAT THE PROPOSAL'S PAGE SAYS IT WOULD DO, read from the page: each section's lines as they are drawn. */
        const toldOn = (own) =>
            own.locator(".told .sec").evaluateAll((sections) =>
                Object.fromEntries(sections.map((sec) => [sec.dataset.section, [...sec.querySelectorAll("[data-line]")].map((row) => ({ name: row.dataset.line, value: row.querySelector("[data-value]").textContent, now: row.querySelector("[data-now]")?.textContent ?? null, differs: row.dataset.change }))])),
            );
        const as = (name, value, now = null) => ({ name, value, now: now === null ? null : `Now: ${now}`, differs: now === null ? "same" : "changed" });

        await step(two, `5a. an account of three where all three approve: ${producer} (the command line's) makes ${D} and invites ${ONE} and ${TWO}; each accepts (${TWO} by ONE press of "Accept"): it needs 3 of 3`, async () => {
            const made = await pushAsProducer([{ sender: producer, service: APP, method: "newAccount", data: { name: D, needed: 3, control: 3, invited: [{ person: ONE, level: APPROVE }, { person: TWO, level: APPROVE }] } }]);
            check(made.code === 0, `${producer} could not make ${D}: ${words(made.said).slice(-300)}`);
            // (ONE's part is not what is walked here: asked of the plugin from ONE's page's own document, one transaction of ONE's.)
            const joining = counted(one);
            const joined = await askPlugin(page1, "accept_invite", { account: D }, ONE);
            check(joined.ok, `${ONE} could not accept the invitation to ${D}: ${joined.error}`);
            const theirs = await costs(one, joining, { pushes: 1 }, `${ONE} accepting`);
            const invite = page2.locator(`#invites [data-invite="${D}"]`);
            await invite.waitFor({ state: "visible", timeout: T });
            const accept = invite.locator(`button[aria-label="Accept @${D}"]`);
            await inView(two.page, accept, "Accept");
            const before = counted(two);
            await press(two, two.page, page2, accept, `Invitations: Accept @${D}`);
            await page2.locator(`#shared [data-group="${D}"][data-pending="false"]`).waitFor({ state: "visible", timeout: T });
            await until(`the invitation of ${D} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            const cost = await costs(two, before, { pushes: 1 }, "Accept");
            await until(`${TWO}'s page saying 3 of 3 of ${D}`, async () => (await text(page2, `#shared [data-group="${D}"] .chip.count`)) === "3 of 3");
            const record = await recordOf(page2, D);
            check(same(record, { members: sorted([`${producer}:approve`, `${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 3, approvers: 3, control: 3, public: false }), `the record of ${D}, read as ${TWO}: ${JSON.stringify(record)}`);
            return `${producer} made ${D} from the command line; ${ONE} accepted (${theirs}); ${TWO}: Accept, ${cost}; the record: needs ${record.needed} of ${record.approvers}, members ${record.members.join(", ")}`;
        });

        /**
         * ONE PROPOSAL, FROM ITS NOTICE TO TWO'S APPROVAL, in a window of `width` x `height`. ONE proposes `change` of
         * the record of D (asked of the plugin from ONE's page's own document: no page reached by pressing proposes).
         * `rules`: the lines the proposal's page must show under "Rules", from the record before and the change.
         */
        const approveOne = async ({ width, height }, change, rules) => {
            const now = await askPlugin(page1, "record", { account: D });
            check(now.ok && now.value && now.value.public === false, `the record of ${D} before the change: ${JSON.stringify(now)}`);
            const next = { needed: now.value.approvals_needed, control: now.value.control_needed, public: now.value.public, lifetime: Number(now.value.lifetime), ...change(now.value) };
            const proposing = counted(one);
            const proposed = await askPlugin(page1, "propose_set_record", { account: D, members: now.value.members.map((m) => ({ account: m.account, checker: m.checker ?? "", key: m.key ?? "", level: m.level, label: m.label ?? "" })), ...next, reason: REASON }, ONE); // prettier-ignore
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            const id = Number(proposed.value);
            const proposal = await costs(one, proposing, { pushes: 1 }, "the proposal");
            // TWO'S WINDOW, as wide and as high as said. The page in it is not loaded again: the notice comes by itself.
            await two.page.setViewportSize({ width, height });
            const row = page2.locator(`#shared [data-group="${D}"] [data-waiting="${id}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            // (In a phone's window a list is scrolled to what is looked for, as a person does. What must be in the
            // window WITHOUT scrolling is the opened proposal's caution and controls, below.)
            if (width <= 700) await row.scrollIntoViewIfNeeded();
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const waits = await notice(row);
            // THE NOTICE: the page's own words are the same whatever was proposed; the reason is the proposer's, quoted under their name.
            check(same(waits, { what: "Waiting for approval", line: `@${ONE} · 1 of 3 approved`, offers: ["Review"], yours: "true", quoted: { by: ONE, words: REASON, under: `@${ONE}` } }), `${TWO}'s page says of what waits: ${JSON.stringify(waits)}`);
            // THAT PAGE TAKES NO APPROVAL: nothing on it that can be pressed says so.
            const approving = await page2.locator("button, a").evaluateAll((all) => all.map((b) => b.textContent.trim()).filter((said) => /approve/i.test(said)));
            check(approving.length === 0, `"New shared account" offers ${JSON.stringify(approving)}`);
            const review = row.locator("button", { hasText: /^Review$/ });
            await inView(two.page, review, "Review");
            await plainWords(two, page2, "New shared account, with something waiting");
            await shot(two, two.page, `5-notice-${width}`);
            // ONE PRESS OF "REVIEW": the dock shows THE PROPOSAL'S OWN PAGE, on the account's page. Nothing is sent.
            const before = counted(two);
            await press(two, two.page, page2, review, `Your shared accounts: Review what waits in @${D}`);
            const own = await until(`the page of proposal ${id} of ${D}`, async () => {
                const frame = frameOf(two.page, APP);
                return frame && frame !== page2 && new URL(frame.url()).pathname === "/" && new URL(frame.url()).hash === `#/${D}/waiting/${id}` ? frame : undefined;
            });
            await own.locator(".told .says").first().waitFor({ state: "visible", timeout: T });
            const looking = await costs(two, before, { pushes: 0 }, "Review");
            check(new URL(two.page.url()).pathname === `/@${APP}/` && new URL(two.page.url()).hash === `#/${D}/waiting/${id}`, `Home's address is ${two.page.url()}`);
            check((await own.locator("body").getAttribute("data-width")) === (width <= 700 ? "narrow" : "wide"), `the page is laid out ${await own.locator("body").getAttribute("data-width")} in a window ${width} wide`);

            // WHAT IS APPROVED, IN FULL, read from the page: every person as they would be, every rule, and beside
            // what differs from now, what it is now. The people are the chain's own (the change leaves them as they are).
            const title = await text(own, ".told .big-title");
            check(title === `Change who controls ${D}: ${next.needed} of 3, 3 listed${next.public ? ", public" : ""}`, `the proposal's page is titled "${title}"`);
            const told = await toldOn(own);
            const people = [...now.value.members.map((m) => as(m.account, LEVEL[m.level])), as("Keys", "None")];
            check(same(Object.keys(told), ["People", "Rules"]), `the proposal's page has the sections ${JSON.stringify(Object.keys(told))}`);
            check(same(told.People, people), `the people, as the proposal's page shows them: ${JSON.stringify(told.People)}; the chain's: ${JSON.stringify(people)}`);
            const wanted = rules(now.value);
            check(same(told.Rules, wanted), `the rules, as the proposal's page shows them: ${JSON.stringify(told.Rules)}; as proposed against now: ${JSON.stringify(wanted)}`);
            check(wanted.some((line) => line.differs === "changed"), "the walk proposed nothing that differs from now");
            check((await own.locator("[data-cannot-say], [data-not-compared]").count()) === 0, `the page says it cannot say, or could not compare: "${words(await own.locator("[data-cannot-say], [data-not-compared]").allInnerTexts().then((all) => all.join(" ")))}"`);
            // THE PROPOSER'S REASON is theirs: quoted under their name, and no line of the page's own.
            const quoted = own.locator(`.facts blockquote.said[data-said-by="${ONE}"]`);
            check((await quoted.count()) === 1 && (await text(quoted, "q")) === REASON, `the reason on the proposal's page: ${JSON.stringify(await own.locator("blockquote.said").allInnerTexts())}`);
            const inOwnVoice = await own.locator("#page").evaluate((root) => {
                const copy = root.cloneNode(true);
                copy.querySelectorAll("[data-said-by]").forEach((theirs) => theirs.remove());
                return copy.textContent;
            });
            check(!inOwnVoice.includes(REASON), "the reason is said in the page's own words too");

            // IN THE WINDOW, WITHOUT SCROLLING: what an approver must know, and under it the approving controls.
            const cautions = (await own.locator(".decide [data-caution] small").allInnerTexts()).map(words);
            check(same(cautions, next.public ? [`${D} would be public. ${MEANS}`] : []), `what an approver must know, beside the controls: ${JSON.stringify(cautions)}`);
            const approve = own.locator('.decide [data-do="approve"]'), reject = own.locator('.decide [data-do="reject"]'); // prettier-ignore
            const offers = await own.locator(".decide button").evaluateAll((all) => all.map((b) => b.textContent.trim()));
            check(same(offers, ["Reject", "Approve"]), `the proposal's page offers ${JSON.stringify(offers)} (this approval is not the last: 2 of 3)`);
            const at = { caution: await inView(two.page, own.locator(".decide [data-caution]"), "what an approver must know"), reject: await inView(two.page, reject, "Reject"), approve: await inView(two.page, approve, "Approve") };
            check(at.caution.y + at.caution.height <= at.approve.y, `the caution (y ${Math.round(at.caution.y)} to ${Math.round(at.caution.y + at.caution.height)}) is not above Approve (y ${Math.round(at.approve.y)})`);
            const longer = await own.evaluate(() => document.documentElement.scrollHeight - window.innerHeight);
            // (The whole description, line by line as it is drawn, for the walk's report.)
            const asRead = (await own.locator(".told").innerText()).split("\n").map(words).filter(Boolean).join(" / ");
            await plainWords(two, own, `the page of proposal ${id} of ${D}`);
            await shot(two, two.page, `5-proposal-${width}`);

            // ONE PRESS OF "APPROVE": one transaction of TWO's, no passkey prompt. The page says it was taken, with the new count.
            const pressing = counted(two);
            await press(two, two.page, own, approve, `the proposal's page: Approve`);
            const said = own.locator(".decide #said");
            await said.waitFor({ state: "visible", timeout: T });
            const cost = await costs(two, pressing, { pushes: 1 }, "Approve");
            check(words(await said.innerText()) === "Approved. 2 of 3 have approved.", `after Approve the page says "${words(await said.innerText())}"`);
            await inView(two.page, said, "what the page says after Approve");
            check((await own.locator('.decide [data-do="approve"]').count()) === 0, "Approve is still offered after it was taken");
            // THE CHAIN: two of three, and it waits for the third.
            const read = await askPlugin(page1, "proposal", { id });
            check(read.ok && read.value, `proposal ${id} could not be read: ${JSON.stringify(read)}`);
            const has = { complete: read.value.complete, approvals: Number(read.value.approvals), needed: Number(read.value.approvals_needed), by: sorted(read.value.approved.map((a) => a.member)), left: read.value.can_still_approve };
            check(same(has, { complete: false, approvals: 2, needed: 3, by: sorted([ONE, TWO]), left: [producer] }), `the chain says of proposal ${id}: ${JSON.stringify(has)}`);
            await shot(two, two.page, `5-approved-${width}`);
            // BACK TO "NEW SHARED ACCOUNT", by the account menu, in the window the walk goes on in.
            await two.page.setViewportSize({ width: 1280, height: 800 });
            page2 = await backToNew(two);
            const again = page2.locator(`#shared [data-group="${D}"] [data-waiting="${id}"]`);
            await again.waitFor({ state: "visible", timeout: T });
            const after = await notice(again);
            check(after.line === `@${ONE} · 2 of 3 approved` && after.yours === "false", `back on "New shared account", the notice says ${JSON.stringify(after)}`);
            const differing = [...told.People, ...told.Rules].filter((line) => line.differs !== "same").map((line) => `${line.name}: ${line.value} (${line.now})`);
            return `proposed by ${ONE}: ${proposal}; the notice: ${waits.line}, [${waits.offers.join(", ")}]; Review: ${looking}; ${new URL(own.url()).hash} in a window ${width}x${height} (the page is ${longer > 0 ? `${longer} px longer than the window` : "no longer than the window"}): "${title}"; people ${told.People.map((line) => `${line.name} ${line.value}`).join(", ")}; differing from now: ${differing.join("; ")}; "${(cautions[0] ?? "").slice(0, 40)}…" at y ${Math.round(at.caution.y)}, [${offers.join(", ")}] at y ${Math.round(at.approve.y)} to ${Math.round(at.approve.y + at.approve.height)} of ${height}; Approve: ${cost}; the page: "Approved. 2 of 3 have approved."; the chain: 2 of 3, waits for ${has.left.join(", ")}; the description as it is read: ${asRead}`;
        };

        await step(two, `5b. ${ONE} proposes that ${D} be public; ${TWO}'s notice has "Review" alone; ONE press: the proposal's own page says in full what it would do, with what public opens and "Approve" in the window (1280x800); ONE press of "Approve": one transaction, no prompt, "Approved.", 2 of 3 on the chain`, () =>
            approveOne({ width: 1280, height: 800 }, () => ({ public: true }), (was) => [as("To send", "3 of 3"), as("To change who controls it", "3 of 3"), as("Public", "Yes", "No"), as("Proposals stay open for", days(Number(was.lifetime)))]));
        await step(two, `5c. the same in a phone's window (390x844), for a second proposal (public, and how long proposals stay open): the proposal in full, with the changed time beside what it is now, what public opens and "Approve" in the window above the tab bar; ONE press of "Approve": one transaction, "Approved.", 2 of 3`, () => {
            const other = (was) => (Number(was.lifetime) === 3 * 86400 ? 2 * 86400 : 3 * 86400);
            return approveOne({ width: 390, height: 844 }, (was) => ({ public: true, lifetime: other(was) }), (was) => [as("To send", "3 of 3"), as("To change who controls it", "3 of 3"), as("Public", "Yes", "No"), as("Proposals stay open for", days(other(was)), days(Number(was.lifetime)))]);
        });

        // ------------------------------------------------------------ the send of what is approved (gofractally/psibase#2711)
        const DAY = 86400;
        /**
         * The people of an account as `propose_set_record` takes them: as the record has them. A key goes back with
         * the 8 bytes of its `checker` as they were read (hex text); the name the record answers beside them
         * (`checker_account`, for showing only) is not handed back.
         */
        const membersOf = (record) => record.members.map((m) => ({ account: m.account, checker: m.checker ?? "", key: m.key ?? "", level: m.level, label: m.label ?? "" }));
        /**
         * `by` (ONE on page1, or TWO on page2) proposes that A's proposals stay open another whole number of days
         * (asked of the plugin from their page's own document: one transaction of theirs). Its people and its rule
         * stay: it needs 2 of 2 before and after.
         */
        const proposeDays = async (p, frame, who, reason) => {
            const now = await askPlugin(frame, "record", { account: A });
            check(now.ok && now.value && Number(now.value.approvals_needed) === 2, `the record of ${A} before the proposal: ${JSON.stringify(now).slice(0, 300)}`);
            const was = Number(now.value.lifetime);
            const next = [3, 2, 5, 7].map((d) => d * DAY).find((seconds) => seconds !== was);
            const proposing = counted(p);
            const proposed = await askPlugin(frame, "propose_set_record", { account: A, members: membersOf(now.value), needed: now.value.approvals_needed, control: now.value.control_needed, public: now.value.public, lifetime: next, reason }, who);
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            return { id: Number(proposed.value), was, next, cost: await costs(p, proposing, { pushes: 1 }, "the proposal") };
        };
        const lifetimeOf = async (frame) => {
            const read = await askPlugin(frame, "record", { account: A });
            check(read.ok && read.value, `the record of ${A} could not be read: ${JSON.stringify(read).slice(0, 300)}`);
            return Number(read.value.lifetime);
        };
        /** The page of proposal `id` of A, in `p`'s window, after ONE press of "Review" on `row` (no transaction). */
        const review = async (p, scope, row, id, what) => {
            const button = row.locator("button", { hasText: /^Review$/ });
            await inView(p.page, button, "Review");
            const before = counted(p);
            await press(p, p.page, scope, button, what);
            const own = await until(`the page of proposal ${id} of ${A}`, async () => {
                const frame = frameOf(p.page, APP);
                return frame && new URL(frame.url()).pathname === "/" && new URL(frame.url()).hash === `#/${A}/waiting/${id}` ? frame : undefined;
            });
            await own.locator(".told .says").first().waitFor({ state: "visible", timeout: T });
            return { own, cost: await costs(p, before, { pushes: 0 }, "Review") };
        };
        /** How proposal `id` of A stands on the chain, as it says it to `frame`'s person; null: it is not open. */
        const openOf = async (frame, id) => {
            const read = await askPlugin(frame, "proposal", { id });
            check(read.ok, `proposal ${id} could not be read: ${JSON.stringify(read).slice(0, 300)}`);
            return read.value && { complete: read.value.complete, approvals: Number(read.value.approvals), needed: Number(read.value.approvals_needed), by: sorted(read.value.approved.map((a) => a.member)) };
        };
        /** How proposal `id` of A ended, as the chain says it to `frame`'s person. */
        const endOf = async (frame, id) => {
            check((await openOf(frame, id)) === null, `proposal ${id} is still open on the chain`);
            const history = await askPlugin(frame, "history", { account: A });
            check(history.ok, `the history of ${A} could not be read: ${history.error}`);
            const closed = history.value.find((c) => Number(c.id) === id);
            check(closed, `proposal ${id} is not in the history of ${A}: ${JSON.stringify(history.value.map((c) => c.id))}`);
            return { outcome: closed.outcome, by: closed.by };
        };
        /** A page of A after a send: the list, with proposal `id` under "Done" as sent and nothing left to press for it. */
        const sentOn = async (own, id) => {
            const done = own.locator(`.prow[data-closed="${id}"]`);
            await done.waitFor({ state: "visible", timeout: T });
            const line = await text(done, ".nm b");
            check((await done.getAttribute("data-outcome")) === "executed" && /^Sent\b/.test(line), `under "Done" the page says of proposal ${id}: "${line}" (${await done.getAttribute("data-outcome")})`);
            const left = await own.locator(`[data-proposal="${id}"], [data-do="approve"], [data-do="send"], #offer`).count();
            check(left === 0, `after the send the page still offers something for proposal ${id}`);
            return line;
        };
        const ruleOn = (scope) => text(scope, `#shared [data-group="${A}"] .chip.count`);
        const buttonsOf = (own) => own.locator(".decide button").evaluateAll((all) => all.map((b) => b.textContent.trim()));
        /** What the page says beside the controls (`#said`), once it says something of the `kind` looked for. */
        const saidOn = async (own, kind) => {
            await own.locator(`#said[data-kind="${kind}"]`).waitFor({ state: "visible", timeout: T }).catch(() => undefined);
            const said = own.locator("#said");
            check((await said.count()) === 1, `the page says nothing beside its controls (looked for "${kind}"); it offers ${JSON.stringify(await buttonsOf(own))}${(await own.locator("#offer").count()) ? ", under a sheet" : ""}`);
            return { words: words(await said.innerText()), kind: await said.getAttribute("data-kind") };
        };
        /**
         * THE OFFER, read from the page of `p`: a sheet in the window, over the proposal's page. Its words, its two
         * controls, which of them is the quiet one; and that the one primary control of the screen is its "Pay from".
         */
        const offerOn = async (p, own, who, approved) => {
            const sheet = own.locator("#offer .sheet");
            await sheet.waitFor({ state: "visible", timeout: T });
            await inView(p.page, sheet, "the offer");
            const read = { title: await text(sheet, "h3"), says: (await sheet.locator("p").allInnerTexts()).map(words), controls: await sheet.locator("button").evaluateAll((all) => all.map((b) => ({ text: b.textContent.trim(), quiet: b.classList.contains("quiet") }))) };
            const want = { title: `@${A} is out of fuel`, says: [`${approved} Not sent.`, `Pay for sending it from @${who}, including the space it uses?`], controls: [{ text: "Not now", quiet: true }, { text: `Pay from ${who}`, quiet: false }] };
            check(same(read, want), `the offer says ${JSON.stringify(read)}, not ${JSON.stringify(want)}`);
            await inView(p.page, sheet.locator('[data-do="not-now"]'), "Not now");
            await inView(p.page, sheet.locator('[data-do="pay"]'), `Pay from ${who}`);
            // (Nothing is said beside the controls behind it yet: the sheet says it.)
            check((await own.locator("#said").count()) === 0, `behind the offer the page says "${words(await own.locator("#said").innerText().catch(() => ""))}"`);
            await plainWords(p, own, `the offer on the page of ${A}`);
            return read;
        };
        /** No sheet, and no word of an offer, on the page. */
        const noOffer = async (own, when) => {
            check((await own.locator("#offer").count()) === 0, `${when} the page shows the offer`);
            const body = words(await own.locator("body").innerText());
            check(!/out of fuel|Pay from|Not now|Paid from/.test(body), `${when} the page says "${/[^.]*(?:out of fuel|Pay from|Not now|Paid from)[^.]*/.exec(body)?.[0]}"`);
        };
        /**
         * THE NODE'S OWN ANSWER to the push the chain refused among those `p`'s browser made since `from`: the last
         * such. As it came (its status and its body's words), for the walk's report.
         */
        const refusedSince = async (p, from) => {
            const pushed = p.pushes.slice(from.pushes);
            await Promise.all(pushed.map((x) => x.read));
            const refused = pushed.filter((x) => x.status !== 200 || !/"outcome":"ok"/.test(x.text)).at(-1);
            check(refused, "no push was refused");
            let body;
            try {
                body = JSON.parse(refused.text);
            } catch {
                body = null;
            }
            return { status: refused.status, outcome: body?.outcome, error: typeof body?.error === "string" ? body.error : JSON.stringify(body?.error ?? null), text: body?.refusal?.text ?? body?.text ?? null, cause: body?.refusal?.cause ?? body?.cause ?? null, action: body?.refusal?.error?.actionIndex ?? null, raw: words(refused.text).slice(0, 400) };
        };
        const asNode = (r) => `status ${r.status}, outcome ${JSON.stringify(r.outcome)}, error ${JSON.stringify(r.error)}, refusal: cause ${JSON.stringify(r.cause)}, text ${JSON.stringify(r.text)}`;
        /**
         * SET-UP, NOT WALKED: the command line's account buys fuel for `account` out of its own PSI, as anybody who
         * holds the network's token may for any account: an ordinary payment of the token to the account's fuel at
         * the billing service (what the boot does for the producers, and tools/roles-demo/roles-demo.sh for its
         * people). The first producer holds the network's treasury (packages/user/Genesis): that it does is asked
         * of the chain here, not taken for granted.
         */
        const FUEL = 1000 * 10000; // 1,000 PSI, in the token's units (4 decimal places)
        const fuel = async (account) => {
            const token = await reads("genesis", "get_token", {});
            check(Number.isInteger(token), `this chain names no token to buy fuel with (genesis::get_token: ${JSON.stringify(token)})`);
            const held = await reads("tokens", "getBalance", { token_id: token, account: producer });
            check(Number(held?.value ?? held) >= FUEL, `${producer} holds too little of token ${token} to buy fuel (tokens::getBalance: ${JSON.stringify(held)})`);
            const bought = await pushAsProducer([{ sender: producer, service: "tokens", method: "transfer", data: { token_id: token, from: { trustee: producer, beneficiary: producer, kind: 0, tag: "0" }, to: { trustee: "vserver", beneficiary: account, kind: 31, tag: "0" }, amount: { value: FUEL }, memo: "fuel for the walk", data: "", flags: 0, terms: 0 } }]);
            check(bought.code === 0, `${producer} could not buy fuel for ${account}: ${words(bought.said).slice(-300)}`);
            return `${producer} paid ${FUEL / 10000} PSI (token ${token}) into the fuel of ${account}, in one transaction of its own from the command line`;
        };
        /**
         * UP TO THE LAST APPROVAL: `proposer` proposes (on `frame`), `p` finds the notice on `scope` by itself, presses
         * "Review", and the proposal's page says what it would do and offers "Reject" and "Approve and send". Answers
         * the page and what was read on the way.
         */
        const toTheLastApproval = async (p, scope, who, proposer, id, was, next, WHY) => {
            const row = scope.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            check(!scope.isDetached() && frameOf(p.page, APP) === scope, `${who}'s page was loaded again`);
            const waits = await notice(row);
            check(same(waits, { what: "Waiting for approval", line: `@${proposer} · 1 of 2 approved`, offers: ["Review"], yours: "true", quoted: { by: proposer, words: WHY, under: `@${proposer}` } }), `${who}'s page says of what waits: ${JSON.stringify(waits)}`);
            const { own, cost: looking } = await review(p, scope, row, id, `Your shared accounts: Review what waits in @${A}`);
            const title = await text(own, ".told .big-title");
            check(title === `Change who controls ${A}: 2 of 2, 2 listed`, `the proposal's page is titled "${title}"`);
            const stay = ((await toldOn(own)).Rules ?? []).find((line) => line.name === "Proposals stay open for");
            check(same(stay, as("Proposals stay open for", days(next), days(was))), `the proposal's page says of how long proposals stay open: ${JSON.stringify(stay)}`);
            // THIS APPROVAL IS THE LAST: the button says what the one press does. WHO PAYS FOR THE SEND is the account,
            // and the page says nothing of the person's own fuel.
            const offers = await buttonsOf(own);
            check(same(offers, ["Reject", "Approve and send"]), `the proposal's page offers ${JSON.stringify(offers)} (this approval is the last: 1 of 2 so far)`);
            const pays = await text(own, ".pays");
            check(pays === `Sending uses the fuel of ${A}.`, `the page says of who pays: "${pays}"`);
            const body = words(await own.locator("body").innerText());
            check(!/your fuel/i.test(body), `the page speaks of the person's own fuel before anything was refused: "${/[^.]*your fuel[^.]*/i.exec(body)?.[0]}"`);
            const twoSteps = await text(own, ".decide .two-step");
            check(twoSteps.includes("Your approval") && twoSteps.includes(`Sent as ${A}`), `the two steps of the press are drawn as "${twoSteps}"`);
            await inView(p.page, own.locator('.decide [data-do="approve"]'), "Approve and send");
            await noOffer(own, "before anything was pressed");
            await plainWords(p, own, `the page of proposal ${id} of ${A}`);
            return { own, waits, looking, stay, offers, pays };
        };
        const APPROVED = "Approved. 2 of 2 have approved.";
        /**
         * ONLY AFTER A STEP THAT FAILED, in a run that goes on past it (GO_ON=1, for a planted fault): a person whom
         * that step left on another page is brought back to "New shared account" by the account menu, so that the
         * next step starts where it would have and is red or green for what it checks itself. In a walk whose steps
         * pass, nobody is anywhere else and this presses nothing.
         */
        const onNew = (p, frame) => !frame.isDetached() && frameOf(p.page, APP) === frame && new URL(frame.url()).pathname === "/new.html";
        const fromNew = async () => {
            if (!onNew(one, page1)) page1 = await backToNew(one);
            if (!onNew(two, page2)) page2 = await backToNew(two);
        };

        await step(two, `5d. THE LAST APPROVAL MEETS THE OFFER: ${A} was made on the page and nobody gave it fuel; ${ONE} proposes; ${TWO}'s notice, "Review", ONE press of "Approve and send": ${TWO}'s approval is applied, ${A}'s own send is refused by the node; the sheet "@${A} is out of fuel", "Not now" and "Pay from ${TWO}"; ONE press of "Pay from ${TWO}": one transaction of ${TWO}'s; "Sent. Paid from @${TWO}."; closed as executed by ${TWO}`, async () => {
            // THE CHAIN BILLS, AND A HAS NOTHING TO PAY WITH: it was made on the page in step 3 and no step so far
            // bought fuel for it. (An account's fuel is told to that account alone: A's cannot be read here.)
            await fromNew();
            const bills = await reads("vserver", "is_billing_enabled", {});
            check(bills === true, `this chain does not bill (is_billing_enabled: ${JSON.stringify(bills)}): the step would show nothing about who pays`);
            const WHY = "Three days are enough to decide";
            const { id, was, next, cost: proposal } = await proposeDays(one, page1, ONE, WHY);
            const { own, waits, looking, stay, offers, pays } = await toTheLastApproval(two, page2, TWO, ONE, id, was, next, WHY);
            await shot(two, two.page, "5d-last-approval");
            // ONE PRESS: TWO's approval (TWO's own transaction, applied), then the account's own send, which the
            // node refuses: the account cannot pay. No passkey prompt.
            const pressing = counted(two);
            await press(two, two.page, own, own.locator('.decide [data-do="approve"]'), "the proposal's page: Approve and send");
            const sheet = await offerOn(two, own, TWO, APPROVED);
            const cost = await costs(two, pressing, { pushes: 2, refused: 1 }, "Approve and send");
            const node = await refusedSince(two, pressing);
            await shot(two, two.page, "5d-offer");
            // THE CHAIN: approved by both, open, and nothing of it was done; nobody sent it.
            const has = await openOf(page1, id);
            check(same(has, { complete: true, approvals: 2, needed: 2, by: sorted([ONE, TWO]) }), `the chain says of proposal ${id}, under the offer: ${JSON.stringify(has)}`);
            check((await lifetimeOf(page1)) === was, `${A}'s proposals stay open ${await lifetimeOf(page1)} s before anybody paid for the send`);
            // ONE PRESS OF "PAY FROM": TWO's own transaction, the send. No passkey prompt.
            const paying = counted(two);
            await press(two, two.page, own, own.locator('#offer [data-do="pay"]'), `the offer: Pay from ${TWO}`);
            const after = await saidOn(own, "sent-paid");
            const paid = await costs(two, paying, { pushes: 1 }, `Pay from ${TWO}`);
            check(same(after, { words: `Sent. Paid from @${TWO}.`, kind: "sent-paid" }), `after "Pay from ${TWO}" the page says ${JSON.stringify(after)}`);
            await inView(two.page, own.locator("#said"), `what the page says after "Pay from ${TWO}"`);
            const done = await sentOn(own, id);
            await plainWords(two, own, `the page of ${A} after the send`);
            await shot(two, two.page, "5d-paid");
            // THE CHAIN: closed as executed, BY TWO (who sent it, and paid); and what it did.
            const ended = await endOf(page1, id);
            check(same(ended, { outcome: "executed", by: TWO }), `the chain says of how proposal ${id} ended: ${JSON.stringify(ended)}`);
            check((await lifetimeOf(page1)) === next, `${A}'s proposals stay open ${await lifetimeOf(page1)} s after the send, not ${next}`);
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            page2 = await backToNew(two);
            await until(`nothing waiting in ${A} on ${TWO}'s page`, async () => (await page2.locator(`#shared [data-group="${A}"] [data-waiting]`).count()) === 0);
            return `the chain bills; ${A} was given no fuel; proposed by ${ONE}: ${proposal}; the notice: ${waits.line}, [${waits.offers.join(", ")}]; Review: ${looking}; ${stay.name}: ${stay.value} (${stay.now}); the page offers [${offers.join(", ")}] and says "${pays}"; "Approve and send": ${cost} (${TWO}'s approval applied; ${A}'s own send refused); THE NODE'S ANSWER TO ${A}'S SEND: ${asNode(node)}; THE SHEET, AS READ: "${sheet.title}" / "${sheet.says.join('" / "')}" / [${sheet.controls.map((c) => `${c.text}${c.quiet ? " (quiet)" : ""}`).join(", ")}]; under it the chain: ${has.approvals} of ${has.needed}, open, nothing changed; "Pay from ${TWO}": ${paid}; the page: "${after.words}", under Done "${done}"; the chain: ${ended.outcome} by ${ended.by}; ${A}'s proposals stay open ${days(next)}`;
        });

        await step(two, `5e. "NOT NOW", THEN "SEND NOW" BY THE OTHER PERSON: ${ONE} proposes; ${TWO} presses "Approve and send" (approval applied, ${A}'s send refused), then "Not now": no transaction, the page says it is approved and not sent because ${A} is out of fuel, "Send now" alone; ${ONE}, from the notice on a page nobody loaded again: "Review", "Send now": ${A}'s send again (refused), the same sheet for ${ONE}; "Pay from ${ONE}": one transaction of ${ONE}'s; "Sent. Paid from @${ONE}."; closed as executed by ${ONE}`, async () => {
            await fromNew();
            const WHY = "Two days are enough to decide";
            const { id, was, next, cost: proposal } = await proposeDays(one, page1, ONE, WHY);
            const { own } = await toTheLastApproval(two, page2, TWO, ONE, id, was, next, WHY);
            const pressing = counted(two);
            await press(two, two.page, own, own.locator('.decide [data-do="approve"]'), "the proposal's page: Approve and send");
            await offerOn(two, own, TWO, APPROVED);
            const cost = await costs(two, pressing, { pushes: 2, refused: 1 }, "Approve and send");
            // "NOT NOW": nothing is sent. The page says how it stands, and "Send now" is the one control.
            const leaving = counted(two);
            await press(two, two.page, own, own.locator('#offer [data-do="not-now"]'), "the offer: Not now");
            const left = await saidOn(own, "approved-not-sent");
            const notNow = await costs(two, leaving, { pushes: 0 }, "Not now");
            check(same(left, { words: `${APPROVED} Not sent: @${A} is out of fuel.`, kind: "approved-not-sent" }), `after "Not now" the page says ${JSON.stringify(left)}`);
            check((await own.locator("#offer").count()) === 0, 'the sheet is still up after "Not now"');
            await inView(two.page, own.locator("#said"), 'what the page says after "Not now"');
            const stays = await buttonsOf(own);
            check(same(stays, ["Send now"]), `after "Not now" the proposal's page offers ${JSON.stringify(stays)}`);
            await inView(two.page, own.locator('.decide [data-do="send"]'), "Send now");
            await plainWords(two, own, `the page of proposal ${id} of ${A}, approved and not sent`);
            await shot(two, two.page, "5e-not-now");
            // (Asked from TWO's page as it is now, the proposal's own: the frame of "New shared account" is gone.)
            const has = await openOf(own, id);
            check(same(has, { complete: true, approvals: 2, needed: 2, by: sorted([ONE, TWO]) }), `the chain says of proposal ${id} after "Not now": ${JSON.stringify(has)}`);
            // WHO IS NOT ONE OF ITS PEOPLE CANNOT SEND IT, approved as it is: the chain, asked directly as the command
            // line's account (its own signed transaction; it is no member of this account), refuses, and it waits.
            const outsider = await pushAsProducer([{ sender: producer, service: APP, method: "sendPreApproved", data: { id } }]);
            check(outsider.code !== 0 && /only a member who may propose or approve may send/.test(outsider.said), `the chain took sendPreApproved(${id}) from ${producer}, who is no member of ${A}: ${words(outsider.said).slice(-300)}`);
            check(same(await openOf(own, id), has), `after ${producer}'s refused send, proposal ${id} on the chain: ${JSON.stringify(await openOf(own, id))}`);
            // THE OTHER PERSON, ONE, who proposed it: the notice is on ONE's page BY ITSELF (nobody loaded it again),
            // with both approvals; "Review"; the page offers "Withdraw" (the proposer's) and "Send now".
            const mine = page1.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await mine.waitFor({ state: "visible", timeout: T });
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            await until(`${ONE}'s page saying 2 of 2 approved of proposal ${id}`, async () => (await notice(mine)).line === `@${ONE} · 2 of 2 approved`);
            const theirs = await notice(mine);
            check(same(theirs.offers, ["Review"]), `${ONE}'s page offers ${JSON.stringify(theirs.offers)} for it`);
            const { own: ones, cost: looking } = await review(one, page1, mine, id, `Your shared accounts: Review what waits in @${A}`);
            const offers = await buttonsOf(ones);
            check(same(offers, ["Withdraw", "Send now"]), `${ONE}'s page of the proposal offers ${JSON.stringify(offers)}`);
            await noOffer(ones, `before ${ONE} pressed anything`);
            await inView(one.page, ones.locator('.decide [data-do="send"]'), "Send now");
            await shot(one, one.page, "5e-ready");
            // ONE PRESS OF "SEND NOW": the ACCOUNT'S send first, again (refused: it has no fuel still); then the same
            // offer, for the person who pressed.
            const sending = counted(one);
            await press(one, one.page, ones, ones.locator('.decide [data-do="send"]'), "the proposal's page: Send now");
            const sheet = await offerOn(one, ones, ONE, APPROVED);
            const sent = await costs(one, sending, { pushes: 1, refused: 1 }, "Send now");
            const node = await refusedSince(one, sending);
            await shot(one, one.page, "5e-offer");
            check(same(await openOf(own, id), has), `under ${ONE}'s offer, proposal ${id} on the chain: ${JSON.stringify(await openOf(own, id))}`);
            const paying = counted(one);
            await press(one, one.page, ones, ones.locator('#offer [data-do="pay"]'), `the offer: Pay from ${ONE}`);
            const after = await saidOn(ones, "sent-paid");
            const paid = await costs(one, paying, { pushes: 1 }, `Pay from ${ONE}`);
            check(same(after, { words: `Sent. Paid from @${ONE}.`, kind: "sent-paid" }), `after "Pay from ${ONE}" the page says ${JSON.stringify(after)}`);
            const done = await sentOn(ones, id);
            await shot(one, one.page, "5e-paid");
            const ended = await endOf(own, id);
            check(same(ended, { outcome: "executed", by: ONE }), `the chain says of how proposal ${id} ended: ${JSON.stringify(ended)}`);
            check((await lifetimeOf(own)) === next, `${A}'s proposals stay open ${await lifetimeOf(own)} s after the send, not ${next}`);
            // BOTH BACK TO "NEW SHARED ACCOUNT", by the account menu: the walk goes on from there.
            page1 = await backToNew(one);
            page2 = await backToNew(two);
            await until(`nothing waiting in ${A} on ${TWO}'s page`, async () => (await page2.locator(`#shared [data-group="${A}"] [data-waiting]`).count()) === 0);
            return `proposed by ${ONE}: ${proposal}; ${TWO}: "Approve and send": ${cost}; "Not now": ${notNow}; the page: "${left.words}", offers [${stays.join(", ")}]; the chain: ${has.approvals} of ${has.needed}, open; ${producer}, no member of ${A}, from the command line: refused, "only a member who may propose or approve may send"; ${ONE}'s notice, by itself: ${theirs.line}, [${theirs.offers.join(", ")}]; Review: ${looking}; ${ONE}'s page offers [${offers.join(", ")}]; "Send now": ${sent} (${A}'s own send, refused); THE NODE'S ANSWER: ${asNode(node)}; THE SHEET, AS READ: "${sheet.title}" / "${sheet.says.join('" / "')}" / [${sheet.controls.map((c) => `${c.text}${c.quiet ? " (quiet)" : ""}`).join(", ")}]; "Pay from ${ONE}": ${paid}; the page: "${after.words}", under Done "${done}"; the chain: ${ended.outcome} by ${ended.by}; ${A}'s proposals stay open ${days(next)}`;
        });

        // ------------------------------------------------------------ whose disk the send's space is (gofractally/psibase#2711)
        /** Who is invited to A by now, as the chain says it at the end of 5e2 (5g holds the record whole). */
        let invitedToA = [];
        /**
         * AN AMOUNT OF DISK AS THE RESOURCES APP WRITES IT: to the byte under 1,000 bytes ("0.000254 MB"), in
         * thousandths of a megabyte above that ("0.002 MB"), in tenths from a tenth on ("1.5 MB", "2.0 GB"); nothing
         * at all is "0.0 MB". The bytes it says, and how far the bytes it stands for may be from them (`within`).
         */
        const diskOf = (written) => {
            const m = /^([\d,]+)\.(\d+) (MB|GB)$/.exec(written);
            check(m, `"${written}" is not an amount of disk as the Resources page writes one`);
            const unit = m[3] === "GB" ? 1e9 : 1e6;
            const bytes = Math.round(Number(`${m[1].replace(/,/g, "")}.${m[2]}`) * unit);
            const finest = unit / 10 ** m[2].length;
            return { bytes, within: bytes === 0 || finest === 1 ? 0 : finest / 2 };
        };
        /** The app that says an account's fuel and disk ("Resources"); the store adds it for every account. */
        const RESOURCES = "vserver";
        const IN_USE = '[data-testid="position-in-use"] td[data-label="Amount"]';
        /**
         * THE PERSON'S OWN RESOURCES PAGE, opened as a person opens it: Home's account menu, its one row "Fuel". It
         * is under the dock, with "Disk in use" (under "Your positions") brought into the window. THE PAGE STAYS AS
         * IT IS BEHIND ANOTHER APP: opened again by the same row it is the same page, not loaded again.
         */
        const diskOn = async (p, who) => {
            const frame = await fromAccountMenu(p, "#me-fuel", RESOURCES, 'the account menu: "Fuel"');
            const amount = frame.locator(IN_USE);
            await amount.waitFor({ state: "visible", timeout: T });
            await amount.scrollIntoViewIfNeeded();
            await inView(p.page, amount, `"Disk in use" on ${who}'s Resources page`);
            return frame;
        };
        /**
         * WHAT THAT PAGE SAYS OF THE PERSON'S DISK, read from it: "Disk in use", and under "History" one line for
         * each transaction of theirs that touched their disk SINCE THE PAGE WAS OPENED, newest first (the network
         * keeps no history for an account that did not ask for one, and the page says so): what it did ("Use",
         * "Free", ...), the figures after it, and a sentence of what it stored and removed and what became of it.
         */
        const diskRead = async (frame) => ({
            inUse: await text(frame, IN_USE),
            lines: await frame.locator('[data-testid="history-row"]').evaluateAll((all) => all.map((row) => ({ kinds: (row.dataset.kind ?? "").split(" ").filter(Boolean), ...Object.fromEntries([...row.querySelectorAll("td[data-label]")].map((cell) => [cell.dataset.label, cell.textContent.trim()])), says: row.querySelector("td:last-child").textContent.trim() }))),
        });

        await step(two, `5e2. WHOSE DISK THE SEND'S SPACE IS: ${A} has no fuel and never had disk; ${ONE} proposes that it invite ${D}, ${E} and ${F} (rows that the account's action writes); ${TWO}: "Approve and send" (approval applied, ${A}'s send refused), "Not now"; Resources by the account menu's "Fuel": "Disk in use" and the list of what each transaction did to ${TWO}'s disk; back by the account menu, the notice before the form, its "Review" in the window as the page opens (a phone's window and a desk's, nothing scrolled), "Review", "Send now" (${A}'s send refused again), "Pay from ${TWO}": the one transaction of ${TWO}'s between the two readings; Resources again, the same page: ONE more line, that transaction's, a use of ${TWO}'s disk, and "Disk in use" higher by it; the three are invited; closed as executed by ${TWO}`, async () => {
            await fromNew();
            // SET-UP, NOT WALKED: two more accounts to be invited. The command line's account makes them, as it made
            // D (5a); nobody but it is in them, and nothing else is done with them.
            const made = await pushAsProducer([E, F].map((name) => ({ sender: producer, service: APP, method: "newAccount", data: { name, needed: 1, control: 1, invited: [] } })));
            check(made.code === 0, `${producer} could not make ${E} and ${F}: ${words(made.said).slice(-300)}`);
            const INVITED = [D, E, F];
            const before = await recordOf(page1, A);
            check(same(before, { members: sorted([`${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 2, approvers: 2, control: 2, public: false }), `the record of ${A} before the proposal: ${JSON.stringify(before)}`);
            // ONE PROPOSES THE INVITATIONS (asked of the plugin from ONE's page's own document: one transaction of
            // ONE's). WHAT THE ACCOUNT'S ACTION WRITES WHEN IT IS SENT: a row for each of the three.
            const WHY = "Three teams that should see our books";
            const proposing = counted(one);
            const proposed = await askPlugin(page1, "propose_invite_members", { account: A, invites: INVITED.map((person) => ({ person, level: "view" })), reason: WHY }, ONE);
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            const id = Number(proposed.value);
            const proposal = await costs(one, proposing, { pushes: 1 }, "the proposal");
            // TWO: the notice, "Review", ONE press of "Approve and send": TWO's approval is applied and the account's
            // own send refused (it has no fuel: 5d); the offer; "Not now". (What the sheet says is 5d's and 5e's.)
            const row = page2.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            const { own } = await review(two, page2, row, id, `Your shared accounts: Review what waits in @${A}`);
            const title = await text(own, ".told .big-title");
            const pressing = counted(two);
            await press(two, two.page, own, own.locator('.decide [data-do="approve"]'), "the proposal's page: Approve and send");
            await offerOn(two, own, TWO, APPROVED);
            const approval = await costs(two, pressing, { pushes: 2, refused: 1 }, "Approve and send");
            const leaving = counted(two);
            await press(two, two.page, own, own.locator('#offer [data-do="not-now"]'), "the offer: Not now");
            await saidOn(own, "approved-not-sent");
            await costs(two, leaving, { pushes: 0 }, "Not now");
            // THE FIRST READING: TWO's own disk as TWO's Resources page says it, before anybody paid for the send.
            const resources = await diskOn(two, TWO);
            const was = await diskRead(resources);
            await shot(two, two.page, "5e2-disk-before");
            const between = counted(two);
            // BACK TO THE PROPOSAL, as a person goes: the account menu's row, the notice (2 of 2 by now), "Review".
            page2 = await backToNew(two);
            const waits = page2.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await waits.waitFor({ state: "visible", timeout: T });
            // WHERE THE NOTICE IS NOW: the page was opened anew, and nothing on it waits for TWO's approval any more
            // (TWO approved). IT WAITS FOR TWO'S OWN PRESS ALL THE SAME: it has its approvals and is TWO's to send. So
            // "Your shared accounts" is BEFORE the form, and the notice's "Review" is in the window as the page
            // opens: NOTHING IS SCROLLED, in a phone's window or in this step's own (which the walk goes on in).
            const lies = [];
            try {
                for (const [width, height] of [[390, 844], [1280, 800]]) {
                    await two.page.setViewportSize({ width, height });
                    const box = await inView(two.page, waits.locator("button", { hasText: /^Review$/ }), "Review").catch((not) => {
                        throw new Error(`${not.message}, in a window of ${width}x${height}, as "New shared account" opens`);
                    });
                    lies.push(`at y ${Math.round(box.y)} of ${height} in a window ${width} wide`);
                    await shot(two, two.page, `5e2-ready-${width}`);
                }
            } finally {
                await two.page.setViewportSize({ width: 1280, height: 800 });
            }
            const says = await notice(waits);
            const { own: ready } = await review(two, page2, waits, id, `Your shared accounts: Review what waits in @${A}`);
            // "SEND NOW": the account's own send again, refused (no fuel still); the same offer; "PAY FROM TWO": TWO's
            // own transaction, the send. No passkey prompt.
            const sending = counted(two);
            await press(two, two.page, ready, ready.locator('.decide [data-do="send"]'), "the proposal's page: Send now");
            await offerOn(two, ready, TWO, APPROVED);
            const sent = await costs(two, sending, { pushes: 1, refused: 1 }, "Send now");
            const paying = counted(two);
            await press(two, two.page, ready, ready.locator('#offer [data-do="pay"]'), `the offer: Pay from ${TWO}`);
            const after = await saidOn(ready, "sent-paid");
            const paid = await costs(two, paying, { pushes: 1 }, `Pay from ${TWO}`);
            check(same(after, { words: `Sent. Paid from @${TWO}.`, kind: "sent-paid" }), `after "Pay from ${TWO}" the page says ${JSON.stringify(after)}`);
            await sentOn(ready, id);
            // (Who is invited by now, as the chain says it to ONE: read here and kept for the steps after, before
            // anything of this step is held to anything. It is held to what was proposed at the step's end.)
            const record = await recordOf(page1, A);
            invitedToA = record.invited;
            // THE SECOND READING, on the same page, which nobody loaded again. BETWEEN THE TWO READINGS TWO'S BROWSER
            // PUSHED TWO TRANSACTIONS AND NO OTHER: the account's own send, refused (nobody is billed for it), and
            // TWO's paid send. So what changed on TWO's disk between them is that one transaction's.
            const span = await costs(two, between, { pushes: 2, refused: 1 }, `between the two readings of ${TWO}'s disk`);
            const there = await diskOn(two, TWO);
            check(there === resources && !resources.isDetached(), `${TWO}'s Resources page was loaded again: its list starts anew`);
            const now = await until(
                `a line more in ${TWO}'s list on the Resources page, of what each transaction did to their disk (it had ${was.lines.length})`,
                async () => {
                    const read = await diskRead(resources);
                    return read.lines.length > was.lines.length ? read : undefined;
                },
                30000,
            );
            check(now.lines.length === was.lines.length + 1 && same(now.lines.slice(1), was.lines), `${TWO}'s list did not gain exactly one line, on top: ${JSON.stringify(now.lines.map((l) => l.says))}, from ${JSON.stringify(was.lines.map((l) => l.says))}`);
            // THAT LINE: what the one transaction stored and removed, and what of it was a use of TWO's disk (from what
            // TWO held reserved, or bought). THE NET OF THE ONE ACTION: the proposal's own rows leave in it, and the
            // rows of the three invitations and of the proposal's end come.
            const line = now.lines[0];
            const bytes = (pattern) => Number((pattern.exec(line.says)?.[1] ?? "0").replace(/,/g, ""));
            const used = bytes(/([\d,]+) B from your reserved disk/) + bytes(/([\d,]+) B bought/);
            check(used > 0 && line.kinds.some((kind) => kind === "useReserved" || kind === "useMarket") && !line.kinds.includes("free"), `the line of the paid send is no use of ${TWO}'s disk: ${JSON.stringify(line)}`);
            // "DISK IN USE" IS HIGHER BY THAT (to the byte where the page writes bytes; within what it rounds where
            // it writes thousandths of a megabyte), and is what the line says it is after it.
            const [low, high] = [diskOf(was.inUse), diskOf(now.inUse)];
            check(line["In use after"] === now.inUse && Math.abs(high.bytes - low.bytes - used) <= low.within + high.within, `"Disk in use" went from ${was.inUse} to ${now.inUse}; the line says ${used} B used and "${line["In use after"]}" in use after it`);
            const drawn = resources.locator('[data-testid="history-row"]').first().locator("td").last();
            await drawn.scrollIntoViewIfNeeded();
            await inView(two.page, drawn, `the line of the paid send in ${TWO}'s list`);
            await shot(two, two.page, "5e2-disk-after");
            // WHAT THE ACCOUNT'S ACTION WROTE, on the chain: the three are invited, each to view, and its people are
            // who they were.
            check(same(record.invited.map((invite) => invite.split(":").slice(0, 2).join(":")), sorted(INVITED.map((name) => `${name}:view`))) && same(record.members, before.members), `the record of ${A} after the send: ${JSON.stringify(record)}`);
            // THE CHAIN: closed as executed, BY TWO (as in 5d: a person is named where a person sent it and paid).
            const ended = await endOf(page1, id);
            check(same(ended, { outcome: "executed", by: TWO }), `the chain says of how proposal ${id} ended: ${JSON.stringify(ended)}`);
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            page2 = await backToNew(two);
            await until(`nothing waiting in ${A} on ${TWO}'s page`, async () => (await page2.locator(`#shared [data-group="${A}"] [data-waiting]`).count()) === 0);
            return `SET-UP: ${producer} made ${E} and ${F} from the command line; proposed by ${ONE}: ${proposal}; "${title}"; "Approve and send": ${approval} (${TWO}'s approval applied; ${A}'s own send refused); "Not now"; ${TWO}'S RESOURCES PAGE, BEFORE: Disk in use ${was.inUse}, ${was.lines.length} line(s) in its list; back on "New shared account" the notice ("${says.what}", "${says.line}") is before the form, its "Review" in the window with nothing scrolled, ${lies.join(" and ")}; "Send now": ${sent} (${A}'s own send); "Pay from ${TWO}": ${paid}; between the two readings: ${span}; AFTER, the same page: Disk in use ${now.inUse}; THE ONE NEW LINE, AS READ: ${line.Action} / Disk ${line.Disk} / Tokens ${line.Tokens} / Reserved after ${line["Reserved after"]} / In use after ${line["In use after"]} / "${line.says}"; so ${used} B of ${TWO}'s disk were used: the net of the one action (the proposal's own rows leave in it); the chain: ${ended.outcome} by ${ended.by}; invited to ${A}: ${record.invited.join(", ")}; ${A}'s own disk is shown to nobody and is not read`;
        });

        await step(two, `5f. THE ACCOUNT HAS FUEL (set-up: ${producer}, from the command line, buys fuel for ${A}): ${ONE} proposes; ${TWO}'s notice, "Review", ONE press of "Approve and send": ${TWO}'s approval and ${A}'s own send, both applied, no prompt; "Approved and sent."; no sheet, nothing offered; closed as executed with nobody named: the account's own send`, async () => {
            await fromNew();
            const fuelled = await fuel(A);
            const WHY = "Five days, so that nobody is hurried";
            const { id, was, next, cost: proposal } = await proposeDays(one, page1, ONE, WHY);
            const { own, offers, pays } = await toTheLastApproval(two, page2, TWO, ONE, id, was, next, WHY);
            await shot(two, two.page, "5f-last-approval");
            const pressing = counted(two);
            await press(two, two.page, own, own.locator('.decide [data-do="approve"]'), "the proposal's page: Approve and send");
            const after = await saidOn(own, "approved-and-sent");
            const cost = await costs(two, pressing, { pushes: 2 }, "Approve and send");
            check(same(after, { words: "Approved and sent.", kind: "approved-and-sent" }), `after "Approve and send" the page says ${JSON.stringify(after)}`);
            await inView(two.page, own.locator("#said"), 'what the page says after "Approve and send"');
            // NO SHEET, NOTHING OFFERED, NOTHING ASKED: the account paid.
            await noOffer(own, "after the account's own send went through");
            const done = await sentOn(own, id);
            await plainWords(two, own, `the page of ${A} after the account's own send`);
            await shot(two, two.page, "5f-sent");
            // THE CHAIN: closed as executed, and NOBODY IS NAMED: the account's own send, which the account paid for,
            // is recorded as it always was. (A person is named only where a person sent it and paid: 5d, 5e.)
            const ended = await endOf(page1, id);
            check(same(ended, { outcome: "executed", by: "" }), `the chain says of how proposal ${id} ended: ${JSON.stringify(ended)} (the account's own send names nobody)`);
            check((await lifetimeOf(page1)) === next, `${A}'s proposals stay open ${await lifetimeOf(page1)} s after the send, not ${next}`);
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            page2 = await backToNew(two);
            await until(`nothing waiting in ${A} on ${TWO}'s page`, async () => (await page2.locator(`#shared [data-group="${A}"] [data-waiting]`).count()) === 0);
            return `SET-UP: ${fuelled}; proposed by ${ONE}: ${proposal}; the page offers [${offers.join(", ")}] and says "${pays}"; "Approve and send": ${cost} (${TWO}'s approval, then ${A}'s own send); the page: "${after.words}", no sheet, under Done "${done}"; the chain: ${ended.outcome}, nobody named (the account's own send); ${A}'s proposals stay open ${days(next)}`;
        });

        await step(two, `5g. "NOT SENT", AND WHY (the account has fuel): ${ONE} proposes that ${A} invite ${GHOST}, a name no account has; ${TWO}'s notice, "Review", ONE press of "Approve and send": the approval is applied, ${A}'s own send is refused by the chain; no sheet; the page says the approval counted, why it was not sent, and offers "Send now"; ONE press of "Send now": refused again, said, and it stays; ${ONE} withdraws it`, async () => {
            await fromNew();
            check((await reads("accounts", "exists", { name: GHOST })) === false, `${GHOST} is an account on this chain: the send would not be refused`);
            // (Who is invited to it by now: those of 5e2, as the chain said them there.)
            const before = await recordOf(page1, A);
            check(same(before, { members: sorted([`${ONE}:approve`, `${TWO}:approve`]), invited: invitedToA, needed: 2, approvers: 2, control: 2, public: false }), `the record of ${A} before the proposal: ${JSON.stringify(before)}`);
            // ONE PROPOSES THE INVITATION (asked of the plugin from ONE's page's own document: one transaction of ONE's).
            // Nothing asks the chain whether the name is an account's until the invitation is made: at the send.
            const WHY = "A new colleague";
            const proposing = counted(one);
            const proposed = await askPlugin(page1, "propose_invite_members", { account: A, invites: [{ person: GHOST, level: "view" }], reason: WHY }, ONE);
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            const id = Number(proposed.value);
            const proposal = await costs(one, proposing, { pushes: 1 }, "the proposal");
            const row = page2.locator(`#shared [data-group="${A}"] [data-waiting="${id}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const waits = await notice(row);
            check(same(waits, { what: "Waiting for approval", line: `@${ONE} · 1 of 2 approved`, offers: ["Review"], yours: "true", quoted: { by: ONE, words: WHY, under: `@${ONE}` } }), `${TWO}'s page says of what waits: ${JSON.stringify(waits)}`);
            const { own, cost: looking } = await review(two, page2, row, id, `Your shared accounts: Review what waits in @${A}`);
            const title = await text(own, ".told .big-title");
            check(title === `Invite ${GHOST} to ${A}`, `the proposal's page is titled "${title}"`);
            const offers = await buttonsOf(own);
            check(same(offers, ["Reject", "Approve and send"]), `the proposal's page offers ${JSON.stringify(offers)} (this approval is the last: 1 of 2 so far)`);
            const approve = own.locator('.decide [data-do="approve"]');
            await inView(two.page, approve, "Approve and send");
            // ONE PRESS: TWO's approval is applied; the account's own send is refused by the chain (the invitation
            // cannot be made). It is not for want of fuel: NO SHEET. No passkey prompt.
            const pressing = counted(two);
            await press(two, two.page, own, approve, "the proposal's page: Approve and send");
            const first = await saidOn(own, "approved-not-sent");
            const cost = await costs(two, pressing, { pushes: 2, refused: 1 }, "Approve and send");
            const node = await refusedSince(two, pressing);
            check(first.kind === "approved-not-sent" && first.words.startsWith(`${APPROVED} Not sent: `) && first.words.includes(`${GHOST} does not exist`), `after "Approve and send" the page says ${JSON.stringify(first)}`);
            await inView(two.page, own.locator("#said"), 'what the page says after "Approve and send"');
            await noOffer(own, "after a send that was refused for another reason than fuel");
            // THE PROPOSAL IS DRAWN AGAIN AS IT IS: it has its approvals, and the one control is "Send now".
            const then = await buttonsOf(own);
            check(same(then, ["Send now"]), `after the approval the proposal's page offers ${JSON.stringify(then)}`);
            const send = own.locator('.decide [data-do="send"]');
            await inView(two.page, send, "Send now");
            await plainWords(two, own, `the page of proposal ${id} of ${A}, approved and not sent`);
            await shot(two, two.page, "5g-approved-not-sent");
            // THE CHAIN: both approved, it is open, and nothing of the send was applied (nobody more is invited).
            const has = await openOf(page1, id);
            check(same(has, { complete: true, approvals: 2, needed: 2, by: sorted([ONE, TWO]) }), `the chain says of proposal ${id}: ${JSON.stringify(has)}`);
            check(same(await recordOf(page1, A), before), `the record of ${A} after the refused send: ${JSON.stringify(await recordOf(page1, A))}`);
            // "SEND NOW": the account's own send again, refused for the same reason; the page says so and the control stays.
            const again = counted(two);
            await press(two, two.page, own, send, "the proposal's page: Send now");
            const second = await saidOn(own, "refused");
            const sending = await costs(two, again, { pushes: 1, refused: 1 }, "Send now");
            check(second.kind === "refused" && second.words.startsWith("Not sent: ") && second.words.includes(`${GHOST} does not exist`), `after "Send now" the page says ${JSON.stringify(second)}`);
            await inView(two.page, own.locator("#said"), 'what the page says after "Send now"');
            await noOffer(own, 'after "Send now" was refused for another reason than fuel');
            const stays = await buttonsOf(own);
            check(same(stays, ["Send now"]), `after the refused send the proposal's page offers ${JSON.stringify(stays)}`);
            await shot(two, two.page, "5g-send-refused");
            check(same(await openOf(page1, id), has), `after the refused send, proposal ${id} on the chain: ${JSON.stringify(await openOf(page1, id))}`);
            // ONE TAKES IT BACK (the proposer's "Withdraw" is on the proposer's page; asked of the plugin here, one
            // transaction of ONE's): it is closed as withdrawn, and it leaves TWO's page by itself.
            const taking = counted(one);
            const withdrawn = await askPlugin(page1, "withdraw", { id }, ONE);
            check(withdrawn.ok, `${ONE} could not withdraw proposal ${id}: ${withdrawn.error}`);
            const back = await costs(one, taking, { pushes: 1 }, "the withdrawal");
            const ended = await endOf(page1, id);
            check(same(ended, { outcome: "withdrawn", by: ONE }), `the chain says of how proposal ${id} ended: ${JSON.stringify(ended)}`);
            check(same(await recordOf(page1, A), before), `the record of ${A} after the withdrawal: ${JSON.stringify(await recordOf(page1, A))}`);
            page2 = await backToNew(two);
            await until(`nothing waiting in ${A} on ${TWO}'s page`, async () => (await page2.locator(`#shared [data-group="${A}"] [data-waiting]`).count()) === 0);
            check((await ruleOn(page2)) === "2 of 2", `${TWO}'s page says of ${A}: "${await ruleOn(page2)}"`);
            return `${GHOST} is no account; proposed by ${ONE}: ${proposal}; the notice: ${waits.line}, [${waits.offers.join(", ")}]; Review: ${looking}; "${title}"; the page offers [${offers.join(", ")}]; "Approve and send": ${cost}; THE NODE'S ANSWER TO ${A}'S SEND: ${asNode(node)}; the page: "${first.words}", no sheet, then offers [${then.join(", ")}]; the chain: ${has.approvals} of ${has.needed}, complete, open, nobody more invited; "Send now": ${sending}; the page: "${second.words}", still [${stays.join(", ")}]; withdrawn by ${ONE}: ${back}; the chain: ${ended.outcome} by ${ended.by}; nothing waits on ${TWO}'s page`;
        });
    }

    if (stopAt >= 6)
        await step(one, `6. a name that is taken (${A}) is refused in the page's words; the form stays with what was typed; nothing was made`, async () => {
            // (ONE came back to "New shared account" by the account menu in 5e: its form is up, empty.)
            await page1.locator("#new-shared #handle").waitFor({ state: "visible", timeout: T });
            check((await page1.locator("#handle").inputValue()) === "", `the form's name holds "${await page1.locator("#handle").inputValue()}" before anything was typed`);
            await type(one, one.page, page1, "#handle", A, "New shared account: the name, again");
            const before = counted(one);
            await press(one, one.page, page1, "#create", "New shared account: Create shared account");
            const problem = page1.locator("#new-shared #problem");
            await problem.waitFor({ state: "visible", timeout: T });
            const said = words(await problem.innerText());
            check(said === `The name ${A} is already taken. Choose another.`, `the page says "${said}"`);
            await inView(one.page, problem, "the refusal");
            check((await page1.locator("#created").count()) === 0, "the page says an account was made");
            check((await page1.locator("#handle").inputValue()) === A, `the field holds "${await page1.locator("#handle").inputValue()}" after the refusal`);
            await onePrimary(page1, "#card", "create");
            // (The chain itself refuses a name that exists: the press is one transaction, pushed and refused.)
            const cost = await costs(one, before, { pushes: 1, refused: 1 }, "Create shared account, for a name that is taken");
            const record = await recordOf(page1, A);
            check(same(record.members, sorted([`${ONE}:approve`, `${TWO}:approve`])), `the people of ${A} after the refused press: ${JSON.stringify(record.members)}`);
            await shot(one, one.page, "6-taken");
            return `"${said}"; ${cost}`;
        });

    if (stopAt >= 7)
        await step(two, `7. an invitation declined: ${ONE} makes ${B} and invites ${TWO}; it shows on ${TWO}'s page by itself; "Decline", one transaction; it is gone, and ${B} has ${ONE} alone`, async () => {
            // (ONE's form is up from step 6, with the taken name in it: the name is replaced, TWO added.)
            await press(one, one.page, page1, "#handle", "New shared account: the name");
            await one.page.keyboard.press(process.platform === "darwin" ? "Meta+A" : "Control+A");
            await one.page.keyboard.type(B, { delay: 10 });
            check((await page1.locator("#handle").inputValue()) === B, `the field holds "${await page1.locator("#handle").inputValue()}"`);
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
            await until(`${ONE}'s page showing ${TWO} invited to ${B}`, async () => same(await people(page1, `#shared [data-group="${B}"] [data-invited]`, "data-invited"), [TWO]));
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
            const theirs = { rule: await text(page1, `#shared [data-group="${B}"] .chip.count`), in: await people(page1, `#shared [data-group="${B}"] [data-face]`, "data-face") };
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
            check(same(after.members, sorted([`${ONE}:approve`, `${TWO}:approve`])) && after.needed === 2, `the record of ${A} after it: ${JSON.stringify(after)}`);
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
