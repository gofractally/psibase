// THE APP'S FIRST PAGE ON A NODE (../new: the list of a person's accounts, and "New account"), WALKED AS TWO PEOPLE
// WOULD: one engine a run (ENGINE=chromium|webkit), two people with a browser profile and a passkey each, who enter
// by the network's front page and do everything from Home.
//
// THE CHAIN is the keeper's (chain.mjs: a node with no test flag, its vault unlocked by the admin's passkey, every
// visitor signs in, sign-up open).
//
// WHERE A PERSON GOES. Home's account menu has ONE row that makes an account, "＋ New account": it leads to the app's
// first page at its making form (/new.html#new). "‹ Your accounts" there leads to the list (/new.html): the
// person's accounts, a row each, and the invitations to them. A row leads to the account's own page
// (/#/<account>/people; /#/<account>/waiting where something waits there for the person). "New account" on the
// list leads to the form, and a press of "Create account" leads back to the list at once.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  ONE and TWO sign up by passkey and are in Home (one passkey each, made at the vault's page)
//   2  ONE: Home's account menu has ONE row that makes an account, "＋ New account", WHATEVER THE STORE LISTS (every
//      row of the menu is read: no other has a "＋", or speaks of a new account or of creating one). ONE press of
//      that row and THE MAKING FORM IS UNDER THE DOCK (/new.html#new): no transaction, no passkey prompt. "Shared
//      accounts" is an app of the store that a new person has not added, AND IS NOT ASKED TO ADD: the row is
//      Home's own, and Home frames its page where the chain says the producers speak for the app's account
//      (Home's README, decision 46). So no page of the App Store comes up on the way, nothing says "Add app", and
//      the dock says no line of its own. Then the form: one primary action, ONE alone among its owners ("You"),
//      AND NOTHING OF APPROVALS: an account of one's own does not read as a committee
//   2b THE PLAIN CASE. ONE names an account of their own (its image is beside the name as it is typed, with its
//      robot). ONE press of "Create account" is ONE transaction and no passkey prompt. ONE IS BACK ON THE LIST AT
//      ONCE, on the same page, and the account is a row of it: "Only you", leading to the account's own page. The
//      chain says the same (the accounts service: it exists under auth-multi; the account's record, read as ONE:
//      one member, one approval)
//   3  A SHARED ONE. ONE press of "New account" on the list: the form, empty. ONE names it and adds TWO by "Add
//      owner": the form asks for "Approvals needed 2 of 2". ONE press of "Create account" is ONE transaction and no
//      passkey prompt. On the list it is ONE's, with one invited: what it needs NOW is never more than the people
//      who are in it. The chain says the same (the record: one member, one approval, TWO invited)
//   4  TWO, in a browser of their own, comes the same way (the row, then "‹ Your accounts": nothing added) and
//      finds the invitation on the list: the account, who is in it, who asked, "Accept" and "Decline". ONE press of
//      "Accept" is ONE transaction. The account is then a row of TWO's list and needs "2 of 2": ON TWO'S PAGE, IN
//      THE RECORD, AND ON ONE'S PAGE, WHICH NOBODY TOUCHED (it is watched)
//   5  A CHANGE THAT THREE MUST APPROVE, AND TWO'S APPROVAL OF IT, which is not the last.
//      5a the command line's account makes a third shared account and invites ONE and TWO; both accept: 3 of 3
//      5b ONE proposes that it be public. NO PAGE REACHED BY PRESSING MAKES A PROPOSAL (that comes with acting as a
//         shared account): it is asked of the plugin from ONE's page's own document, one transaction of ONE's. It
//         shows on TWO's list BY ITSELF, as a count on the account's row: "1 to approve". THE LIST TAKES NO
//         APPROVAL: no button of it says Approve. The row leads to the account's own page at what waits
//         (/#/<account>/waiting), where the proposal is a card: "1 of 3", the proposer's reason quoted under their
//         name, and ONE control, "Review". THE TWO PRESSES, the row and "Review", are NO transaction and no passkey
//         prompt: the account's page then shows THE PROPOSAL'S OWN PAGE (/#/<account>/waiting/<proposal>), which
//         says IN FULL what it would do, read here from the page: every person at their level (the chain's own
//         people), how many are keys, what a send and a change of control would need, public "Yes" with "Now: No"
//         beside it, how long proposals stay open; the reason quoted as ONE's, in no line of the page's own. WHAT
//         PUBLIC OPENS AND THE APPROVING CONTROLS ARE IN THE WINDOW (1280x800) without scrolling, the caution above
//         "Approve". ONE press of "Approve" is ONE transaction and no passkey prompt; the page says "Approved. 2 of
//         3 have approved."; the chain says 2 of 3, not complete. Back on the list nothing waits there for TWO
//      5c the same once more in a phone's window (390x844), for a second proposal that also changes how long
//         proposals stay open: the changed figure with what it is now, and the controls in the window
//      THE SEND OF WHAT IS APPROVED: THE ACCOUNT PAYS FIRST, A MEMBER PAYS ONLY BY THE PAGE'S OFFER
//      (gofractally/psibase#2711). The first shared account (step 3: made on the page, and NOBODY GAVE IT FUEL; this
//      chain bills) needs 2 of 2 throughout. Each proposal changes how long its proposals stay open (asked of the
//      plugin from the proposer's page's own document, as in 5b), so that what a send did is read from the chain.
//      A PERSON'S BROWSER PUSHES TWO KINDS OF TRANSACTION HERE, and both are counted as its pushes: the person's
//      own, which their key signs, and the account's own send, which carries no key and which the account is billed
//      for. No press here asks the passkey.
//      5d THE LAST APPROVAL MEETS THE OFFER. ONE proposes; TWO's list says "1 to approve"; the row, "Review"; the
//         proposal's page offers "Reject" and "Approve and send", says "Sending uses the fuel of <account>." and
//         nothing of TWO's fuel. ONE press of "Approve and send": TWO's approval (applied) and the account's own
//         send (REFUSED BY THE NODE: the account cannot pay; the node's answer is printed as it came). The page
//         shows the offer, a sheet in the window: "@<account> is out of fuel" / "Approved. 2 of 2 have approved. Not
//         sent." / "Pay for sending it from @TWO, including the space it uses?" with "Not now" and "Pay from TWO".
//         Nothing of TWO's was sent for the send yet; the chain has it approved, open, and nothing changed. ONE
//         press of "Pay from TWO": ONE transaction, TWO's own; "Sent. Paid from @TWO."; closed as executed BY TWO,
//         and what it proposed is so
//      5e "NOT NOW", THEN "SEND NOW" BY THE OTHER PERSON. ONE proposes; TWO presses "Approve and send" (the
//         approval applied, the account's send refused), then "Not now": NO transaction; the page says "Approved.
//         2 of 2 have approved. Not sent: @<account> is out of fuel." and offers "Send now" alone. The command
//         line's account, no member, asks the chain to send it as itself: refused ("only a member who may propose
//         or approve may send"). ONE, on a list nobody loaded again, has "1 to send" on the account's row by itself;
//         the row, "Review"; ONE's page offers "Withdraw" (ONE proposed it) and "Send now". ONE press of "Send
//         now": the ACCOUNT'S send again (refused: it has no fuel still), and the same sheet, for ONE: "Pay for
//         sending it from @ONE, including the space it uses?". ONE press of "Pay from ONE": one transaction of
//         ONE's; "Sent. Paid from @ONE."; closed as executed BY ONE
//      5e2 WHOSE DISK THE SEND'S SPACE IS. Whoever pays for a transaction pays for what its actions store, and that
//         space is then theirs: it does not come back to them when the account removes the rows. THE ACCOUNT'S
//         ACTION HERE WRITES ROWS: it invites three accounts (SET-UP, not walked: the command line's account makes
//         two more shared accounts to be invited). The account has no fuel and never had disk of its own. ONE
//         proposes; TWO presses "Approve and send" (the approval applied, the account's send refused), then "Not
//         now". TWO opens Resources (Home's account menu, its row "Fuel") and reads "Disk in use" and the list of
//         what each transaction did to their disk; goes back by the account menu: THE ACCOUNT'S ROW SAYS "1 TO
//         SEND" IN THE WINDOW AS THE LIST OPENS, in a phone's window (390x844) and in a desk's (1280x800), with
//         nothing scrolled: it has its approvals and is TWO's to send. The row, "Review", "Send now" (the account's
//         send again, refused), "Pay from TWO": ONE transaction of TWO's, THE ONLY ONE OF TWO'S BETWEEN THE TWO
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
//   6  A NAME THE PERSON HAS keeps "Create account" off, and the form says why at the button. A NAME THAT IS
//      SOMEBODY ELSE'S is the network's to refuse: ONE press, one transaction, refused; on the list the account is
//      a row that says "Not created" and why, with "Edit" and "Remove". Nothing was made
//   7  AN INVITATION DECLINED: ONE presses "Edit" on the refused row (the form, as it was asked for), gives it a
//      free name and adds TWO; the refused row is gone and the account is ONE's with one invited; TWO's list shows
//      the invitation by itself; "Decline", one transaction; it is gone from TWO's list and ONE's row says "Only
//      you" by itself; the account still has ONE alone and needs 1
//   8  SOMEBODY NOT INVITED CANNOT JOIN: asked of the plugin from the page's own document (no page offers the
//      press), and of the chain from the command line as another account: refused, and the people are who they were
//   9  AN INVITATION TAKEN BACK is gone for the person invited, by itself. NO PAGE OFFERS THAT PRESS (the service
//      has the action, `withdrawInvite`; no page and no call of the plugin sends it): the account that invited is
//      the command line's here, which makes a shared account, invites TWO, and takes the invitation back
//  10  every press was made where the thing is drawn; no request left for a name that is not the chain's
//  11  THE APP'S BARE ADDRESS LEADS TO THE LIST AND ADDS NO STEP OF HISTORY (../site/page-config.js `list`): with
//      another app in front, TWO goes to Home's address of the app with nothing after it (no page links to it: a
//      person has it from a bookmark, or types it). The list is under the dock, and the browser's own Back leads
//      to where TWO was before, never to the bare address again
//  12  THE ACCOUNT MADE BY THE ONE ROW IS IN THE MENU'S LIST, AND ITS ROW ENTERS IT. Home's account menu lists the
//      accounts ONE is in, and no other; the one made in 2b is among them. ONE press of its row, nothing signed:
//      Home goes on AS THE ACCOUNT. Not a label: Home's own state names it and the way to it, the bar says it, and
//      AN APP OPENED THEN (Profile, by its icon on Home's home screen) IS TOLD THE ACCOUNT by the network's library,
//      which is what every app asks. The page of the person's accounts stays the PERSON's (it is the account's own
//      auth service's page, which acts for the person whatever account is in use)
//  13  THE WAY BACK: the account menu's "← Return to @<person>", one press, nothing signed: Home is the person's
//      again, and the app in front is loaded anew and told the person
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
    ENGINE, HOME, T, accountMenu, askPlugin, check, closeBrowser, costs, counted, counts, frameOf, freeName, fromAccountMenu, fromHomeScreen, homeState, inView, notes, onePrimary, person, plainWords, press, reads, red, reds,
    refusedNames, shot, signUp, step, tally, toldTo, type, until, words,
} from "./walk-lib.mjs"; // prettier-ignore

const APP = "auth-multi";
/** Home's one row that makes an account, and the page it leads to: the app's first page (the list where it has no fragment, the making form at "#new"). */
const ROW = "#me-make";
const FIRST = "/new.html";
/** The app that says an account's fuel and disk ("Resources"); the store adds it for every account. */
const RESOURCES = "vserver";
/** The level of a member that approves, as the service numbers it (auth_multi_core::APPROVE). */
const APPROVE = 3;
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
const producer = handOff().chain.producer;
let one, two;
try {
    const ONE = freeName("w1"), TWO = freeName("w2"), A = freeName("sa"), B = freeName("sb"), C = freeName("sc"), D = freeName("sd"), E = freeName("se"), F = freeName("sf"), GHOST = freeName("gh"), OWN = freeName("my"); // prettier-ignore
    console.log(`the walk: ${ENGINE}; ${ONE} and ${TWO}; ${ONE}'s own account ${OWN}; shared accounts ${A}, ${B}, and ${C}, ${D}, ${E} and ${F} (the command line's) at https://home.${ROOT}`);
    one = await person("one", { width: 1280, height: 800 });
    two = await person("two", { width: 1280, height: 800 });
    /**
     * ONE's page and TWO's page of the app: the frame under the dock in their window. On the list each stays as it is
     * while the other person acts: what changes on it then came by itself. A row of the list and Home's own row load
     * another page of the app in a new frame: `page1` and `page2` are then that one.
     */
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
    /** Whether `frame` shows the app's first page at `hash` ("": the list; "#new": the making form). */
    const at = (frame, hash) => new URL(frame.url()).pathname === FIRST && new URL(frame.url()).hash === hash;
    /** HOME'S OWN ADDRESS, once it names `pathname` (and `hash`, where one is given): a page tells Home of its place, and Home writes it. */
    const homeAt = (p, pathname, hash, what) =>
        until(what, async () => {
            const now = new URL(p.page.url());
            if (now.pathname !== pathname || (hash !== undefined && now.hash !== hash)) throw new Error(`Home's address is ${now.pathname}${now.hash}`);
            return true;
        });
    /** The making form under the dock, once it is drawn: the frame Home shows it in. */
    const formUp = (p) =>
        until('"New account" under the dock', async () => {
            const shown = frameOf(p.page, APP);
            return shown && at(shown, "#new") && (await shown.locator("#new-account #handle").isVisible().catch(() => false)) ? shown : undefined;
        });
    /**
     * Home's account menu, for somebody who has NOT added the app: it has ONE row that makes an account, "＋ New
     * account". ONE press, and the making form is under the dock. NOTHING ELSE IS PRESSED AND NOTHING IS SENT: no page
     * of the App Store on the way (nothing before this in the walk opens the store, so no frame of it exists in the
     * person's window), no "Add app", no line of the dock's own (the one over the store's page, or the plain one),
     * no transaction, no passkey prompt.
     */
    const openForm = async (p) => {
        const menu = await accountMenu(p);
        // EVERY ROW OF THE MENU THAT MAKES AN ACCOUNT, whatever the store lists: one that is marked as such, has a
        // "＋", or speaks of a new account or of creating one. (Two such rows are two a person cannot tell apart.)
        const rows = await menu.locator("button, a").evaluateAll((all) => all.filter((row) => row.matches("[data-make]") || /^\s*＋|new account|create/i.test(row.textContent)).map((row) => `#${row.id}: ${row.textContent.trim()}`));
        check(same(rows, [`${ROW}: ＋ New account`]), `Home's account menu has these rows that make an account: ${JSON.stringify(rows)}`);
        await inView(p.page, menu.locator(ROW), 'the menu\'s row "New account"');
        const before = counted(p);
        await press(p, p.page, p.page, `#panel-me.open ${ROW}:visible`, 'the account menu: "＋ New account"');
        // WHAT HOME PUTS IN FRONT AT THE PRESS: the app's own page. (The App Store's page of it, where the person
        // was asked to add the app first, is the fault this holds: gofractally/psibase#2765.)
        const front = await until(`"New account" in front, or the App Store's page of ${APP}`, async () => {
            const active = (await homeState(p.page)).active;
            return active === APP || active === "appstore" ? active : undefined;
        });
        check(front === APP, `the press on Home's own row brought up the App Store's page of ${APP}, not the page it offers: "${words(await p.page.locator("#carried").innerText().catch(() => ""))}"`);
        const frame = await formUp(p);
        check(!frameOf(p.page, "appstore"), `a page of the App Store was shown on the way to "New account"`);
        // (The dock's two lines: the one over the store's page, with its "Not now", and the plain one for an address it frames nothing for.)
        const lines = p.page.locator('#carried button[data-do="carried-no"], #stray');
        check((await lines.count()) === 0, `the dock says a line of its own with the page: "${words((await p.page.locator("#carried, #stray").allInnerTexts()).join(" "))}"`);
        // THE ADDRESS DECIDES THE VIEW: Home's own address names the app and the page's place in it.
        await homeAt(p, `/@${APP}${FIRST}`, "#new", "Home's address naming the app's making form");
        return { frame, cost: await costs(p, before, { pushes: 0 }, 'the row "＋ New account"') };
    };
    /** From the making form to the list, by the form's own way back: the same page, nothing loaded. */
    const toList = async (p, frame) => {
        await press(p, p.page, frame, "#back", "New account: ‹ Your accounts");
        await until("the list of the person's accounts", async () => !frame.isDetached() && at(frame, "") && (await frame.locator('#page[data-at="some"], #page[data-at="none"]').count()) > 0);
        return frame;
    };
    /**
     * Back to the list from another page of the app, as a person goes: the account menu's row (the app is not in their
     * list, and need not be: Home frames it as in step 2), then the form's "‹ Your accounts".
     */
    const backToList = async (p) => {
        await accountMenu(p);
        await press(p, p.page, p.page, `#panel-me.open ${ROW}:visible`, 'the account menu: "＋ New account"');
        return toList(p, await formUp(p));
    };
    /** The row of `account` among "Your accounts", once the network has it: it is then the way to the account's own page. */
    const rowOf = async (scope, account) => {
        const row = scope.locator(`#accounts a.account-row[data-account="${account}"][data-state="made"]`);
        await row.waitFor({ state: "visible", timeout: T });
        return row;
    };
    /** What a row of the list says: who runs the account (as it is drawn: what only somebody who hears the page is told is left out), what waits there for the person, and where the row leads. */
    const rowSays = async (row) => ({
        runs: await row.locator(".chip.count").first().evaluate((drawn) => {
            const copy = drawn.cloneNode(true);
            copy.querySelectorAll(".sr, svg").forEach((part) => part.remove());
            return copy.textContent.replace(/\s+/g, " ").trim();
        }),
        waits: (await row.locator(".wait").allInnerTexts()).map(words),
        leads: await row.getAttribute("href"),
    });
    /** A count the list says by itself on the row of `account`: waited for, on a page nobody loads. */
    const waitsFor = (scope, account, who, want) => until(`${who}'s list saying ${JSON.stringify(want)} on the row of ${account}`, async () => same((await rowSays(await rowOf(scope, account))).waits, want));
    /** The robot in an account's image at `selector`: the ring alone is there first (the drawings are fetched when the page first draws one). */
    const robotIn = (scope, selector, what) => until(`the robot in ${what}`, async () => (await scope.locator(`${selector} svg g path[fill-rule="evenodd"]`).count()) > 0);
    /**
     * THE ONE PRIMARY ACTION OF THE LIST: among what is drawn in `within`, exactly one thing is drawn as the primary
     * action, a button or a link, and it is the one named. (The form's own is a button: the library's `onePrimary`.)
     */
    const oneAction = async (scope, within, id) => {
        const primaries = await scope.locator(`${within} button.primary:visible, ${within} a.primary:visible`).evaluateAll((all) => all.map((b) => b.id || b.textContent.trim()));
        check(primaries.length === 1 && primaries[0] === id, `the screen ${within} has ${primaries.length} primary action(s) (${primaries.join(", ") || "none"}), not the one "${id}"`);
    };
    /** The making form from the list, by the list's one action: the same page. */
    const newFromList = async (p, frame) => {
        await press(p, p.page, frame, "#new", "Your accounts: New account");
        await until("the making form", async () => !frame.isDetached() && at(frame, "#new") && (await frame.locator("#new-account #handle").isVisible()));
    };
    /** A name typed over the one the field holds. */
    const retype = async (p, frame, name) => {
        await press(p, p.page, frame, "#handle", "New account: the name");
        await p.page.keyboard.press(process.platform === "darwin" ? "Meta+A" : "Control+A");
        await p.page.keyboard.type(name, { delay: 10 });
        check((await frame.locator("#handle").inputValue()) === name, `the field holds "${await frame.locator("#handle").inputValue()}"`);
    };
    /** Somebody added to the owners, by "Add owner" where the form has one owner so far. */
    const addOwner = async (p, frame, person) => {
        await press(p, p.page, frame, "#more-owners", "New account: Add owner");
        await type(p, p.page, frame, "#add-owner", person, "New account: the owner to add");
        await press(p, p.page, frame, "#add", "New account: Add");
        await frame.locator(`#owners [data-owner="${person}"]`).waitFor({ state: "visible", timeout: T });
    };
    /** ONE press of "Create account", and the person is back on the list at once, on the same page, with `name` a row of it. */
    const create = async (p, frame, name) => {
        await onePrimary(frame, "#card", "create");
        await inView(p.page, frame.locator("#create"), "Create account");
        await press(p, p.page, frame, "#create", "New account: Create account");
        await until(`the list, with ${name} a row of it`, async () => at(frame, "") && (await frame.locator(`#accounts [data-account="${name}"]`).count()) > 0);
        check(!frame.isDetached() && frameOf(p.page, APP) === frame, "the page was loaded again at the press");
    };

    await step(one, `1a. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));
    await step(two, `1b. ${TWO} signs up by passkey, in a browser of their own`, () => signUp(two, TWO));

    if (stopAt >= 2) {
        await step(one, `2. ${ONE}: Home's account menu has ONE row that makes an account, "＋ New account"; ONE press and the making form is under the dock: no transaction, no page of the App Store, no "Add app"; one form, one primary action, ${ONE} alone among its owners, nothing of approvals`, async () => {
            const opened = await openForm(one);
            page1 = opened.frame;
            check((await text(page1, "#new-account h1")) === "New account", `the form's title is "${await text(page1, "#new-account h1")}"`);
            check(same(await names(page1, "#owners [data-owner]", "data-owner"), [ONE]), `the owners are ${JSON.stringify(await names(page1, "#owners [data-owner]", "data-owner"))}`);
            check((await text(page1, `#owners [data-owner="${ONE}"] .badge`)) === "You", "the person's own row is not marked");
            // THE PLAIN CASE DOES NOT READ AS A COMMITTEE: nothing counts approvals until there is a second owner.
            const form = words(await page1.locator("#new-account").innerText());
            check((await page1.locator("#needed").count()) === 0 && !/\d of \d|approv/i.test(form), `with one owner the form speaks of approvals: "${form}"`);
            await onePrimary(page1, "#card", "create");
            check(await page1.locator("#create").isDisabled(), "Create account can be pressed with no name typed");
            await inView(one.page, page1.locator("#create"), "Create account");
            await plainWords(one, page1, "New account, the form");
            await shot(one, one.page, "2-form");
            return `the row, one press: ${opened.cost}, no page of the App Store, no line of the dock's; ${new URL(page1.url()).host}${new URL(page1.url()).pathname}${new URL(page1.url()).hash}: "${await text(page1, "#owners-title")}" ${ONE} alone, nothing of approvals`;
        });

        await step(one, `2b. THE PLAIN CASE, an account of ${ONE}'s own: named ${OWN}, ONE press of "Create account": one transaction, no prompt; ${ONE} is back on the list at once and ${OWN} is a row of it, "Only you", with its robot; the chain has it with ${ONE} alone`, async () => {
            await type(one, one.page, page1, "#handle", OWN, "New account: the name");
            check((await page1.locator("#handle").inputValue()) === OWN, `the field holds "${await page1.locator("#handle").inputValue()}"`);
            // (The image of the account of that name is beside the field as it is typed: its ring, and its robot once the drawings are in.)
            await robotIn(page1, "#handle-image", `the image beside the name ${OWN}`);
            await until('"Create account" on', async () => page1.locator("#create").isEnabled());
            // (Read as it is, with no wait: a line that is not there is what is looked for.)
            const off = (await page1.locator("#why-off").allInnerTexts()).map(words);
            check(off.length === 0, `the form says "${off.join(" ")}" of a name that can be made`);
            check((await reads("accounts", "exists", { name: OWN })) === false, `${OWN} exists before it is made`);
            const before = counted(one);
            // BACK ON THE LIST AT ONCE, on the same page: the account is a row of it before the network has it.
            await create(one, page1, OWN);
            const row = await rowOf(page1, OWN);
            const cost = await costs(one, before, { pushes: 1 }, "Create account");
            const said = await rowSays(row);
            check(same(said, { runs: "Only you", waits: [], leads: `/#/${OWN}/people` }), `the list says of ${OWN}: ${JSON.stringify(said)}`);
            await robotIn(row, `[data-image-of="${OWN}"]`, `the image of ${OWN} in its row`);
            await oneAction(page1, "#page", "new");
            await inView(one.page, page1.locator("#new"), "New account");
            check((await page1.locator("#not-live").count()) === 0, 'the list says "Not live"');
            // THE CHAIN, asked beside the page.
            const account = await reads("accounts", "getAccount", { name: OWN });
            check(account?.authService === APP, `the accounts service says of ${OWN}: ${JSON.stringify(account)}`);
            const record = await recordOf(page1, OWN);
            check(same(record, { members: [`${ONE}:approve`], invited: [], needed: 1, approvers: 1, control: 1, public: false }), `the record of ${OWN}, read as ${ONE}: ${JSON.stringify(record)}`);
            await plainWords(one, page1, "the list, with an account of one's own");
            await shot(one, one.page, "2b-own");
            return `${cost}; the list: ${OWN} "${said.runs}", leading to ${said.leads}; the chain: auth service ${account.authService}; the record: needs ${record.needed} of ${record.approvers}, members ${record.members.join(", ")}`;
        });
    }

    if (stopAt >= 3)
        await step(one, `3. A SHARED ONE: ONE press of "New account" on the list and the form is up, empty; named ${A}, "Add owner", ${TWO} added: "Approvals needed 2 of 2"; ONE press of "Create account": one transaction; on the list ${A} is ${ONE}'s with one invited, and needs 1 until ${TWO} accepts`, async () => {
            await newFromList(one, page1);
            check(frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again on the way to the form`);
            check((await page1.locator("#handle").inputValue()) === "" && same(await names(page1, "#owners [data-owner]", "data-owner"), [ONE]), `the form opens holding "${await page1.locator("#handle").inputValue()}", with the owners ${JSON.stringify(await names(page1, "#owners [data-owner]", "data-owner"))}`);
            await type(one, one.page, page1, "#handle", A, "New account: the name");
            await addOwner(one, page1, TWO);
            check(same(await names(page1, "#owners [data-owner]", "data-owner"), [ONE, TWO]), `the owners are ${JSON.stringify(await names(page1, "#owners [data-owner]", "data-owner"))}`);
            // (Two owners: the form asks for both, by itself. That is the "2 approvals" of this walk.)
            const asked = `${await text(page1, "#needed-title")} ${await text(page1, "#needed-count")}`;
            check(asked === "Approvals needed 2 of 2", `with two owners the form asks for "${asked}"`);
            check((await page1.locator("#handle").inputValue()) === A, `the field holds "${await page1.locator("#handle").inputValue()}"`);
            check((await reads("accounts", "exists", { name: A })) === false, `${A} exists before it is made`);
            const before = counted(one);
            await create(one, page1, A);
            const row = await rowOf(page1, A);
            const cost = await costs(one, before, { pushes: 1 }, "Create account");
            // WHAT IT NEEDS NOW IS NEVER MORE THAN WHO IS IN IT: asked 2 of 2, it is ONE's alone with TWO invited.
            const said = await rowSays(row);
            check(same(said, { runs: "You · 1 invited", waits: [], leads: `/#/${A}/people` }), `the list says of ${A}: ${JSON.stringify(said)}`);
            const listed = sorted(await names(page1, '#accounts [data-state="made"]', "data-account"));
            check(same(listed, sorted([OWN, A])), `the list has ${JSON.stringify(listed)}`);
            // THE CHAIN, asked beside the page.
            const account = await reads("accounts", "getAccount", { name: A });
            check(account?.authService === APP, `the accounts service says of ${A}: ${JSON.stringify(account)}`);
            const record = await recordOf(page1, A);
            check(same(record, { members: [`${ONE}:approve`], invited: [`${TWO}:approve:${ONE}`], needed: 1, approvers: 1, control: 1, public: false }), `the record of ${A}, read as ${ONE}: ${JSON.stringify(record)}`);
            await plainWords(one, page1, "the list, with a shared account made");
            await shot(one, one.page, "3-made");
            return `asked "${asked}"; ${cost}; the list: ${A} "${said.runs}"; the chain: auth service ${account.authService}; the record: needs ${record.needed} of ${record.approvers}, members ${record.members.join(", ")}, invited ${record.invited.join(", ")}`;
        });

    if (stopAt >= 4)
        await step(two, `4. ${TWO} comes the same way, "‹ Your accounts", and finds the invitation on the list; ONE press of "Accept": one transaction; ${A} is a row of ${TWO}'s list and needs 2 of 2, on both pages and in the record`, async () => {
            const opened = await openForm(two);
            page2 = await toList(two, opened.frame);
            const invite = page2.locator(`#invites [data-invite="${A}"]`);
            await invite.waitFor({ state: "visible", timeout: T });
            check((await text(page2, "#invites h2")) === "Invitations", `the section is titled "${await text(page2, "#invites h2")}"`);
            // (An account that one person runs has no count: nothing reads "1 of 1".)
            const shown = { account: await text(invite, ".line .account-name"), counts: await invite.locator(".chip.count").count(), by: await text(invite, "small .account-name"), in: await people(invite, "[data-face]", "data-face") };
            check(same(shown, { account: `@${A}`, counts: 0, by: `@${ONE}`, in: [ONE] }), `the invitation says ${JSON.stringify(shown)}`);
            const accept = invite.locator(`button[aria-label="Accept @${A}"]`), decline = invite.locator(`button[aria-label="Decline @${A}"]`); // prettier-ignore
            check(words(await accept.innerText()) === "Accept" && words(await decline.innerText()) === "Decline", `its buttons say "${words(await accept.innerText())}" and "${words(await decline.innerText())}"`);
            await inView(two.page, accept, "Accept");
            await plainWords(two, page2, "the list, with an invitation");
            await shot(two, two.page, "4-invited");
            const before = counted(two);
            await press(two, two.page, page2, accept, `Invitations: Accept @${A}`);
            const mine = await rowOf(page2, A);
            await until(`the invitation of ${A} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            const cost = await costs(two, before, { pushes: 1 }, "Accept");
            await until(`${TWO}'s list saying 2 of 2 of ${A}`, async () => (await rowSays(mine)).runs === "2 of 2");
            const said = await rowSays(mine);
            check(same(said, { runs: "2 of 2", waits: [], leads: `/#/${A}/people` }), `${TWO}'s list says of ${A}: ${JSON.stringify(said)}`);
            // ONE'S PAGE, WHICH NOBODY TOUCHED: the same document, and it says so by itself.
            const theirs = await rowOf(page1, A);
            await until(`${ONE}'s list saying 2 of 2 of ${A}`, async () => (await rowSays(theirs)).runs === "2 of 2");
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            check(same(await rowSays(theirs), said), `${ONE}'s list says of ${A}: ${JSON.stringify(await rowSays(theirs))}`);
            check((await page1.locator("#not-live").count()) === 0 && (await page2.locator("#not-live").count()) === 0, 'a page says "Not live"');
            const record = await recordOf(page1, A);
            check(same(record, { members: sorted([`${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 2, approvers: 2, control: 2, public: false }), `the record of ${A}, read as ${ONE}: ${JSON.stringify(record)}`);
            await shot(two, two.page, "4-accepted");
            await shot(one, one.page, "4-accepted");
            return `the row, one press: ${opened.cost}, no page of the App Store; "‹ Your accounts"; the invitation: ${shown.account}, from ${shown.by}; Accept: ${cost}; both lists: ${A} "${said.runs}"; the record: needs ${record.needed} of ${record.approvers}, a change of its people ${record.control}`;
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
        /**
         * A proposal's card on the account's own page, under "Waiting": how many approved, the proposer's reason
         * quoted under their name, and what the card offers (ONE control: a card takes no approval).
         */
        const cardOf = async (card) => {
            const quoted = card.locator("blockquote.said");
            return { count: await text(card, ".meter small b"), offers: await card.locator("button, a").evaluateAll((all) => all.map((b) => b.textContent.trim())), quoted: (await quoted.count()) ? { by: await quoted.getAttribute("data-said-by"), words: await text(quoted, "q") } : null };
        };
        /**
         * FROM THE LIST TO A PROPOSAL'S OWN PAGE, as a person goes, in `p`'s window: the row of `account` (it says what
         * waits there for them, and leads to the account's own page at what waits), then the proposal's card there,
         * whose one control is "Review". TWO PRESSES, NOTHING SENT. Answers the account's page, at the proposal; what
         * the card said; and what the two presses cost.
         */
        const toProposal = async (p, scope, account, id) => {
            const row = await rowOf(scope, account);
            // (In a phone's window a list is scrolled to what is looked for, as a person does. What must be in the
            // window WITHOUT scrolling is the opened proposal's caution and controls.)
            const narrow = p.page.viewportSize().width <= 700;
            if (narrow) await row.scrollIntoViewIfNeeded();
            const leads = await row.getAttribute("href");
            check(leads === `/#/${account}/waiting`, `the row of ${account} leads to ${leads} while something waits there for the person`);
            const before = counted(p);
            await press(p, p.page, scope, row, `Your accounts: @${account}`);
            const own = await until(`the page of ${account}, at what waits`, async () => {
                const frame = frameOf(p.page, APP);
                return frame && frame !== scope && new URL(frame.url()).pathname === "/" && new URL(frame.url()).hash === `#/${account}/waiting` ? frame : undefined;
            });
            const card = own.locator(`.card[data-proposal="${id}"]`);
            await card.waitFor({ state: "visible", timeout: T });
            const said = await cardOf(card);
            const review = card.locator('[data-do="open"]');
            if (narrow) await review.scrollIntoViewIfNeeded();
            await inView(p.page, review, "Review");
            await press(p, p.page, own, review, `@${account}, Waiting: Review`);
            await until(`the page of proposal ${id} of ${account}`, async () => new URL(own.url()).hash === `#/${account}/waiting/${id}`);
            await own.locator(".told .says").first().waitFor({ state: "visible", timeout: T });
            return { own, card: said, cost: await costs(p, before, { pushes: 0 }, "the row, then Review") };
        };
        /** WHAT THE PROPOSAL'S PAGE SAYS IT WOULD DO, read from the page: each section's lines as they are drawn. */
        const toldOn = (own) =>
            own.locator(".told .sec").evaluateAll((sections) =>
                Object.fromEntries(sections.map((sec) => [sec.dataset.section, [...sec.querySelectorAll("[data-line]")].map((row) => ({ name: row.dataset.line, value: row.querySelector("[data-value]").textContent, now: row.querySelector("[data-now]")?.textContent ?? null, differs: row.dataset.change }))])),
            );
        const as = (name, value, now = null) => ({ name, value, now: now === null ? null : `Now: ${now}`, differs: now === null ? "same" : "changed" });

        await step(two, `5a. an account of three where all three approve: ${producer} (the command line's) makes ${D} and invites ${ONE} and ${TWO}; each accepts (${TWO} by ONE press of "Accept"): it needs 3 of 3`, async () => {
            const made3 = await pushAsProducer([{ sender: producer, service: APP, method: "newAccount", data: { name: D, needed: 3, control: 3, invited: [{ person: ONE, level: APPROVE }, { person: TWO, level: APPROVE }] } }]); // prettier-ignore
            check(made3.code === 0, `${producer} could not make ${D}: ${words(made3.said).slice(-300)}`);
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
            const row = await rowOf(page2, D);
            await until(`the invitation of ${D} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            const cost = await costs(two, before, { pushes: 1 }, "Accept");
            await until(`${TWO}'s list saying 3 of 3 of ${D}`, async () => (await rowSays(row)).runs === "3 of 3");
            const record = await recordOf(page2, D);
            check(same(record, { members: sorted([`${producer}:approve`, `${ONE}:approve`, `${TWO}:approve`]), invited: [], needed: 3, approvers: 3, control: 3, public: false }), `the record of ${D}, read as ${TWO}: ${JSON.stringify(record)}`);
            return `${producer} made ${D} from the command line; ${ONE} accepted (${theirs}); ${TWO}: Accept, ${cost}; the record: needs ${record.needed} of ${record.approvers}, members ${record.members.join(", ")}`;
        });

        /**
         * ONE PROPOSAL, FROM THE LIST TO TWO'S APPROVAL, in a window of `width` x `height`. ONE proposes `change` of
         * the record of D (asked of the plugin from ONE's page's own document: no page reached by pressing proposes).
         * `rules`: the lines the proposal's page must show under "Rules", from the record before and the change.
         */
        const approveOne = async ({ width, height }, change, rules) => {
            const now = await askPlugin(page1, "record", { account: D });
            check(now.ok && now.value && now.value.public === false, `the record of ${D} before the change: ${JSON.stringify(now)}`);
            const next = { needed: now.value.approvals_needed, control: now.value.control_needed, public: now.value.public, lifetime: Number(now.value.lifetime), ...change(now.value) };
            const proposing = counted(one);
            const proposed = await askPlugin(page1, "propose_set_record", { account: D, members: now.value.members.map((m) => ({ account: m.account, key_service: m.key_service ?? "", key: m.key ?? "", level: m.level, label: m.label ?? "" })), ...next, reason: REASON }, ONE); // prettier-ignore
            check(proposed.ok, `the proposal was not taken: ${proposed.error}`);
            const id = Number(proposed.value);
            const proposal = await costs(one, proposing, { pushes: 1 }, "the proposal");
            // TWO'S WINDOW, as wide and as high as said. The list in it is not loaded again: the count comes by itself.
            await two.page.setViewportSize({ width, height });
            await waitsFor(page2, D, TWO, ["1 to approve"]);
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const row = await rowOf(page2, D);
            const waits = await rowSays(row);
            check(same(waits, { runs: "3 of 3", waits: ["1 to approve"], leads: `/#/${D}/waiting` }), `${TWO}'s list says of ${D}: ${JSON.stringify(waits)}`);
            // THE LIST TAKES NO APPROVAL: no button of it says so (its buttons answer invitations and open what explains the page).
            const approving = await page2.locator("button").evaluateAll((all) => all.map((b) => b.textContent.trim()).filter((said) => /approve|reject|send/i.test(said)));
            check(approving.length === 0, `the list offers ${JSON.stringify(approving)}`);
            // (In a phone's window a list is scrolled to what is looked for, as a person does.)
            if (width <= 700) await row.scrollIntoViewIfNeeded();
            await inView(two.page, row, `the row of ${D}`);
            await plainWords(two, page2, "the list, with something waiting");
            await shot(two, two.page, `5-list-${width}`);
            // TWO PRESSES, THE ROW AND THE CARD'S "REVIEW": the account's page shows THE PROPOSAL'S OWN PAGE. Nothing is sent.
            const { own, card, cost: looking } = await toProposal(two, page2, D, id);
            check(same(card, { count: "1 of 3", offers: ["Review"], quoted: { by: ONE, words: REASON } }), `the card of proposal ${id} says ${JSON.stringify(card)}`);
            await homeAt(two, `/@${APP}/`, `#/${D}/waiting/${id}`, "Home's address naming the proposal's page");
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
            // BACK TO THE LIST, by the account menu, in the window the walk goes on in: nothing waits in D for TWO now.
            await two.page.setViewportSize({ width: 1280, height: 800 });
            page2 = await backToList(two);
            await waitsFor(page2, D, TWO, []);
            const after = await rowSays(await rowOf(page2, D));
            check(same(after, { runs: "3 of 3", waits: [], leads: `/#/${D}/people` }), `back on the list, the row of ${D} says ${JSON.stringify(after)}`);
            const differing = [...told.People, ...told.Rules].filter((line) => line.differs !== "same").map((line) => `${line.name}: ${line.value} (${line.now})`);
            return `proposed by ${ONE}: ${proposal}; the list: ${D} "${waits.waits.join(", ")}"; its card: ${card.count}, [${card.offers.join(", ")}]; the row and Review: ${looking}; ${new URL(own.url()).hash} in a window ${width}x${height} (the page is ${longer > 0 ? `${longer} px longer than the window` : "no longer than the window"}): "${title}"; people ${told.People.map((line) => `${line.name} ${line.value}`).join(", ")}; differing from now: ${differing.join("; ")}; "${(cautions[0] ?? "").slice(0, 40)}…" at y ${Math.round(at.caution.y)}, [${offers.join(", ")}] at y ${Math.round(at.approve.y)} to ${Math.round(at.approve.y + at.approve.height)} of ${height}; Approve: ${cost}; the page: "Approved. 2 of 3 have approved."; the chain: 2 of 3, waits for ${has.left.join(", ")}; the description as it is read: ${asRead}`;
        };

        await step(two, `5b. ${ONE} proposes that ${D} be public; ${TWO}'s list says "1 to approve" by itself; the row, then the card's one control, "Review": the proposal's own page says in full what it would do, with what public opens and "Approve" in the window (1280x800); ONE press of "Approve": one transaction, no prompt, "Approved.", 2 of 3 on the chain`, () =>
            approveOne({ width: 1280, height: 800 }, () => ({ public: true }), (was) => [as("To send", "3 of 3"), as("To change who controls it", "3 of 3"), as("Public", "Yes", "No"), as("Proposals stay open for", days(Number(was.lifetime)))]));
        await step(two, `5c. the same in a phone's window (390x844), for a second proposal (public, and how long proposals stay open): the proposal in full, with the changed time beside what it is now, what public opens and "Approve" in the window above the tab bar; ONE press of "Approve": one transaction, "Approved.", 2 of 3`, () => {
            const other = (was) => (Number(was.lifetime) === 3 * 86400 ? 2 * 86400 : 3 * 86400);
            return approveOne({ width: 390, height: 844 }, (was) => ({ public: true, lifetime: other(was) }), (was) => [as("To send", "3 of 3"), as("To change who controls it", "3 of 3"), as("Public", "Yes", "No"), as("Proposals stay open for", days(other(was)), days(Number(was.lifetime)))]);
        });

        // ------------------------------------------------------------ the send of what is approved (gofractally/psibase#2711)
        const DAY = 86400;
        /** The people of an account as `propose_set_record` takes them: as the record has them. */
        const membersOf = (record) => record.members.map((m) => ({ account: m.account, key_service: m.key_service ?? "", key: m.key ?? "", level: m.level, label: m.label ?? "" }));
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
        const runsOn = async (scope) => (await rowSays(await rowOf(scope, A))).runs;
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
            // (Nothing is said beside the controls behind it yet: the sheet says it. Read as it is, with no wait:
            // a line that is not there is what is looked for, and waiting for its words would wait out the time
            // a locator gives a thing to come.)
            const behind = (await own.locator("#said").allInnerTexts()).map(words);
            check(behind.length === 0, `behind the offer the page says "${behind.join(" ")}"`);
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
         * UP TO THE LAST APPROVAL: `proposer` proposes (on `frame`), `p`'s list (`scope`) says by itself that one waits
         * there for their approval; the row, then the card's "Review", and the proposal's page says what it would do
         * and offers "Reject" and "Approve and send". Answers the page and what was read on the way.
         */
        const toTheLastApproval = async (p, scope, who, proposer, id, was, next, WHY) => {
            await waitsFor(scope, A, who, ["1 to approve"]);
            check(!scope.isDetached() && frameOf(p.page, APP) === scope, `${who}'s page was loaded again`);
            const { own, card: waits, cost: looking } = await toProposal(p, scope, A, id);
            check(same(waits, { count: "1 of 2", offers: ["Review"], quoted: { by: proposer, words: WHY } }), `the card of proposal ${id} says ${JSON.stringify(waits)}`);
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
         * that step left on another page is brought back to the list by the account menu, so that the next step
         * starts where it would have and is red or green for what it checks itself. In a walk whose steps pass,
         * nobody is anywhere else and this presses nothing.
         */
        const onList = (p, frame) => !frame.isDetached() && frameOf(p.page, APP) === frame && at(frame, "");
        const bothOnList = async () => {
            if (!onList(one, page1)) page1 = await backToList(one);
            if (!onList(two, page2)) page2 = await backToList(two);
        };

        await step(two, `5d. THE LAST APPROVAL MEETS THE OFFER: ${A} was made on the page and nobody gave it fuel; ${ONE} proposes; ${TWO}'s list says "1 to approve"; the row, "Review", ONE press of "Approve and send": ${TWO}'s approval is applied, ${A}'s own send is refused by the node; the sheet "@${A} is out of fuel", "Not now" and "Pay from ${TWO}"; ONE press of "Pay from ${TWO}": one transaction of ${TWO}'s; "Sent. Paid from @${TWO}."; closed as executed by ${TWO}`, async () => {
            // THE CHAIN BILLS, AND A HAS NOTHING TO PAY WITH: it was made on the page in step 3 and no step so far
            // bought fuel for it. (An account's fuel is told to that account alone: A's cannot be read here.)
            await bothOnList();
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
            page2 = await backToList(two);
            await waitsFor(page2, A, TWO, []);
            return `the chain bills; ${A} was given no fuel; proposed by ${ONE}: ${proposal}; the card: ${waits.count}, [${waits.offers.join(", ")}]; the row and Review: ${looking}; ${stay.name}: ${stay.value} (${stay.now}); the page offers [${offers.join(", ")}] and says "${pays}"; "Approve and send": ${cost} (${TWO}'s approval applied; ${A}'s own send refused); THE NODE'S ANSWER TO ${A}'S SEND: ${asNode(node)}; THE SHEET, AS READ: "${sheet.title}" / "${sheet.says.join('" / "')}" / [${sheet.controls.map((c) => `${c.text}${c.quiet ? " (quiet)" : ""}`).join(", ")}]; under it the chain: ${has.approvals} of ${has.needed}, open, nothing changed; "Pay from ${TWO}": ${paid}; the page: "${after.words}", under Done "${done}"; the chain: ${ended.outcome} by ${ended.by}; ${A}'s proposals stay open ${days(next)}`;
        });

        await step(two, `5e. "NOT NOW", THEN "SEND NOW" BY THE OTHER PERSON: ${ONE} proposes; ${TWO} presses "Approve and send" (approval applied, ${A}'s send refused), then "Not now": no transaction, the page says it is approved and not sent because ${A} is out of fuel, "Send now" alone; ${ONE}, whose list says "1 to send" on a page nobody loaded again: the row, "Review", "Send now": ${A}'s send again (refused), the same sheet for ${ONE}; "Pay from ${ONE}": one transaction of ${ONE}'s; "Sent. Paid from @${ONE}."; closed as executed by ${ONE}`, async () => {
            await bothOnList();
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
            // (Asked from TWO's page as it is now, the proposal's own: the frame of the list is gone.)
            const has = await openOf(own, id);
            check(same(has, { complete: true, approvals: 2, needed: 2, by: sorted([ONE, TWO]) }), `the chain says of proposal ${id} after "Not now": ${JSON.stringify(has)}`);
            // WHO IS NOT ONE OF ITS PEOPLE CANNOT SEND IT, approved as it is: the chain, asked directly as the command
            // line's account (its own signed transaction; it is no member of this account), refuses, and it waits.
            const outsider = await pushAsProducer([{ sender: producer, service: APP, method: "sendPreApproved", data: { id } }]);
            check(outsider.code !== 0 && /only a member who may propose or approve may send/.test(outsider.said), `the chain took sendPreApproved(${id}) from ${producer}, who is no member of ${A}: ${words(outsider.said).slice(-300)}`);
            check(same(await openOf(own, id), has), `after ${producer}'s refused send, proposal ${id} on the chain: ${JSON.stringify(await openOf(own, id))}`);
            // THE OTHER PERSON, ONE, who proposed it: ONE's list says BY ITSELF (nobody loaded it again) that one is
            // ready to send; the row, the card's "Review"; the page offers "Withdraw" (the proposer's) and "Send now".
            await waitsFor(page1, A, ONE, ["1 to send"]);
            check(!page1.isDetached() && frameOf(one.page, APP) === page1, `${ONE}'s page was loaded again`);
            const theirs = await rowSays(await rowOf(page1, A));
            const { own: ones, card: ready, cost: looking } = await toProposal(one, page1, A, id);
            check(same(ready, { count: "2 of 2", offers: ["Review"], quoted: { by: ONE, words: WHY } }), `the card of proposal ${id} on ${ONE}'s page says ${JSON.stringify(ready)}`);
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
            // BOTH BACK TO THE LIST, by the account menu: the walk goes on from there.
            page1 = await backToList(one);
            page2 = await backToList(two);
            await waitsFor(page2, A, TWO, []);
            return `proposed by ${ONE}: ${proposal}; ${TWO}: "Approve and send": ${cost}; "Not now": ${notNow}; the page: "${left.words}", offers [${stays.join(", ")}]; the chain: ${has.approvals} of ${has.needed}, open; ${producer}, no member of ${A}, from the command line: refused, "only a member who may propose or approve may send"; ${ONE}'s list, by itself: ${A} "${theirs.waits.join(", ")}"; its card: ${ready.count}, [${ready.offers.join(", ")}]; the row and Review: ${looking}; ${ONE}'s page offers [${offers.join(", ")}]; "Send now": ${sent} (${A}'s own send, refused); THE NODE'S ANSWER: ${asNode(node)}; THE SHEET, AS READ: "${sheet.title}" / "${sheet.says.join('" / "')}" / [${sheet.controls.map((c) => `${c.text}${c.quiet ? " (quiet)" : ""}`).join(", ")}]; "Pay from ${ONE}": ${paid}; the page: "${after.words}", under Done "${done}"; the chain: ${ended.outcome} by ${ended.by}; ${A}'s proposals stay open ${days(next)}`;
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

        await step(two, `5e2. WHOSE DISK THE SEND'S SPACE IS: ${A} has no fuel and never had disk; ${ONE} proposes that it invite ${D}, ${E} and ${F} (rows that the account's action writes); ${TWO}: "Approve and send" (approval applied, ${A}'s send refused), "Not now"; Resources by the account menu's "Fuel": "Disk in use" and the list of what each transaction did to ${TWO}'s disk; back by the account menu, the account's row says "1 to send" in the window as the list opens (a phone's window and a desk's, nothing scrolled); the row, "Review", "Send now" (${A}'s send refused again), "Pay from ${TWO}": the one transaction of ${TWO}'s between the two readings; Resources again, the same page: ONE more line, that transaction's, a use of ${TWO}'s disk, and "Disk in use" higher by it; the three are invited; closed as executed by ${TWO}`, async () => {
            await bothOnList();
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
            // TWO: the row, "Review", ONE press of "Approve and send": TWO's approval is applied and the account's
            // own send refused (it has no fuel: 5d); the offer; "Not now". (What the sheet says is 5d's and 5e's.)
            await waitsFor(page2, A, TWO, ["1 to approve"]);
            const { own } = await toProposal(two, page2, A, id);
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
            // BACK TO THE PROPOSAL, as a person goes: the account menu's row, "‹ Your accounts", the account's row, "Review".
            page2 = await backToList(two);
            await waitsFor(page2, A, TWO, ["1 to send"]);
            const waits = await rowOf(page2, A);
            // WHERE IT IS SAID NOW: the list was opened anew, and nothing in A waits for TWO's approval any more (TWO
            // approved). IT WAITS FOR TWO'S OWN PRESS ALL THE SAME: it has its approvals and is TWO's to send. The
            // account's row says so, and IS IN THE WINDOW AS THE LIST OPENS: NOTHING IS SCROLLED, in a phone's window
            // or in this step's own (which the walk goes on in).
            const lies = [];
            try {
                for (const [width, height] of [[390, 844], [1280, 800]]) {
                    await two.page.setViewportSize({ width, height });
                    const box = await inView(two.page, waits.locator('.wait[data-wait="send"]'), '"1 to send"').catch((not) => {
                        throw new Error(`${not.message}, in a window of ${width}x${height}, as the list opens`);
                    });
                    lies.push(`at y ${Math.round(box.y)} of ${height} in a window ${width} wide`);
                    await shot(two, two.page, `5e2-ready-${width}`);
                }
            } finally {
                await two.page.setViewportSize({ width: 1280, height: 800 });
            }
            const says = await rowSays(waits);
            const { own: ready } = await toProposal(two, page2, A, id);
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
            page2 = await backToList(two);
            await waitsFor(page2, A, TWO, []);
            return `SET-UP: ${producer} made ${E} and ${F} from the command line; proposed by ${ONE}: ${proposal}; "${title}"; "Approve and send": ${approval} (${TWO}'s approval applied; ${A}'s own send refused); "Not now"; ${TWO}'S RESOURCES PAGE, BEFORE: Disk in use ${was.inUse}, ${was.lines.length} line(s) in its list; back on the list the row of ${A} says "${says.waits.join(", ")}", in the window with nothing scrolled, ${lies.join(" and ")}; "Send now": ${sent} (${A}'s own send); "Pay from ${TWO}": ${paid}; between the two readings: ${span}; AFTER, the same page: Disk in use ${now.inUse}; THE ONE NEW LINE, AS READ: ${line.Action} / Disk ${line.Disk} / Tokens ${line.Tokens} / Reserved after ${line["Reserved after"]} / In use after ${line["In use after"]} / "${line.says}"; so ${used} B of ${TWO}'s disk were used: the net of the one action (the proposal's own rows leave in it); the chain: ${ended.outcome} by ${ended.by}; invited to ${A}: ${record.invited.join(", ")}; ${A}'s own disk is shown to nobody and is not read`;
        });

        await step(two, `5f. THE ACCOUNT HAS FUEL (set-up: ${producer}, from the command line, buys fuel for ${A}): ${ONE} proposes; ${TWO}'s list says "1 to approve"; the row, "Review", ONE press of "Approve and send": ${TWO}'s approval and ${A}'s own send, both applied, no prompt; "Approved and sent."; no sheet, nothing offered; closed as executed with nobody named: the account's own send`, async () => {
            await bothOnList();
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
            page2 = await backToList(two);
            await waitsFor(page2, A, TWO, []);
            return `SET-UP: ${fuelled}; proposed by ${ONE}: ${proposal}; the page offers [${offers.join(", ")}] and says "${pays}"; "Approve and send": ${cost} (${TWO}'s approval, then ${A}'s own send); the page: "${after.words}", no sheet, under Done "${done}"; the chain: ${ended.outcome}, nobody named (the account's own send); ${A}'s proposals stay open ${days(next)}`;
        });

        await step(two, `5g. "NOT SENT", AND WHY (the account has fuel): ${ONE} proposes that ${A} invite ${GHOST}, a name no account has; ${TWO}'s list says "1 to approve"; the row, "Review", ONE press of "Approve and send": the approval is applied, ${A}'s own send is refused by the chain; no sheet; the page says the approval counted, why it was not sent, and offers "Send now"; ONE press of "Send now": refused again, said, and it stays; ${ONE} withdraws it`, async () => {
            await bothOnList();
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
            await waitsFor(page2, A, TWO, ["1 to approve"]);
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const { own, card: waits, cost: looking } = await toProposal(two, page2, A, id);
            check(same(waits, { count: "1 of 2", offers: ["Review"], quoted: { by: ONE, words: WHY } }), `the card of proposal ${id} says ${JSON.stringify(waits)}`);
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
            page2 = await backToList(two);
            await waitsFor(page2, A, TWO, []);
            check((await runsOn(page2)) === "2 of 2", `${TWO}'s list says of ${A}: "${await runsOn(page2)}"`);
            return `${GHOST} is no account; proposed by ${ONE}: ${proposal}; the card: ${waits.count}, [${waits.offers.join(", ")}]; the row and Review: ${looking}; "${title}"; the page offers [${offers.join(", ")}]; "Approve and send": ${cost}; THE NODE'S ANSWER TO ${A}'S SEND: ${asNode(node)}; the page: "${first.words}", no sheet, then offers [${then.join(", ")}]; the chain: ${has.approvals} of ${has.needed}, complete, open, nobody more invited; "Send now": ${sending}; the page: "${second.words}", still [${stays.join(", ")}]; withdrawn by ${ONE}: ${back}; the chain: ${ended.outcome} by ${ended.by}; nothing waits on ${TWO}'s page`;
        });
    }

    if (stopAt >= 6)
        await step(one, `6. a name ${ONE} has (${A}) keeps "Create account" off, with why at the button; a name that is somebody else's (${TWO}) is the network's to refuse: ONE press, one transaction, refused; on the list it is a row that says "Not created" and why, with "Edit" and "Remove"; nothing was made`, async () => {
            // (ONE came back to the list by the account menu in 5e.)
            await newFromList(one, page1);
            check((await page1.locator("#handle").inputValue()) === "", `the form's name holds "${await page1.locator("#handle").inputValue()}" before anything was typed`);
            // A NAME THE PERSON HAS: the page knows the press would be refused. The button is off, and says why.
            await type(one, one.page, page1, "#handle", A, "New account: the name");
            const off = page1.locator("#why-off");
            await off.waitFor({ state: "visible", timeout: T });
            const why = words(await off.innerText());
            check(why === `You already have @${A}.` && (await page1.locator("#create").isDisabled()), `of a name the person has the form says "${why}", and Create account is ${(await page1.locator("#create").isDisabled()) ? "off" : "on"}`);
            await inView(one.page, off, "why Create account is off");
            // A NAME THAT IS SOMEBODY ELSE'S: the page cannot know. Typed over the other, and the button is on.
            await retype(one, page1, TWO);
            await until('"Create account" on', async () => page1.locator("#create").isEnabled());
            const holder = await reads("accounts", "getAccount", { name: TWO });
            const before = counted(one);
            await create(one, page1, TWO);
            // THE NETWORK'S REFUSAL COMES TO THE ACCOUNT'S ROW: not created, why, and what the person can do.
            const row = page1.locator(`#accounts [data-account="${TWO}"][data-state="refused"]`);
            await row.waitFor({ state: "visible", timeout: T });
            const said = { chip: await text(row, ".chip.count"), why: await text(row, ".why"), offers: await row.locator("a, button").evaluateAll((all) => all.map((b) => b.textContent.trim())) };
            check(same(said, { chip: "Not created", why: `The name ${TWO} is already taken. Choose another.`, offers: ["Edit", "Remove"] }), `the list says of what was refused: ${JSON.stringify(said)}`);
            await inView(one.page, row.locator(".why"), "why it was not created");
            await inView(one.page, row.locator(`a[aria-label="Edit @${TWO}"]`), "Edit");
            // (The chain itself refuses a name that exists: the press is one transaction, pushed and refused.)
            const cost = await costs(one, before, { pushes: 1, refused: 1 }, "Create account, for a name that is taken");
            check(same(await reads("accounts", "getAccount", { name: TWO }), holder), `the account ${TWO} after the refused press: ${JSON.stringify(await reads("accounts", "getAccount", { name: TWO }))}, before it ${JSON.stringify(holder)}`);
            check((await page1.locator(`#accounts [data-account="${TWO}"][data-state="made"]`).count()) === 0, `the list has ${TWO} as an account of ${ONE}'s`);
            await plainWords(one, page1, "the list, with one that was refused");
            await shot(one, one.page, "6-taken");
            return `of ${A}: "${why}", Create account off; of ${TWO}: ${cost}; the list: "${said.chip}", "${said.why}", [${said.offers.join(", ")}]`;
        });

    if (stopAt >= 7)
        await step(two, `7. an invitation declined: ${ONE} presses "Edit" on the refused row (the form, as it was asked for), names it ${B} and adds ${TWO}; the refused row is gone; the invitation shows on ${TWO}'s list by itself; "Decline", one transaction; it is gone, and ${B} is ${ONE}'s alone`, async () => {
            // "EDIT": the making form, filled in with what was asked for.
            await press(one, one.page, page1, page1.locator(`#accounts [data-account="${TWO}"] a[aria-label="Edit @${TWO}"]`), `Your accounts: Edit @${TWO}`);
            await until("the making form, as it was asked for", async () => at(page1, `#new/${TWO}`) && (await page1.locator("#handle").inputValue()) === TWO);
            check(same(await names(page1, "#owners [data-owner]", "data-owner"), [ONE]), `the form opens with the owners ${JSON.stringify(await names(page1, "#owners [data-owner]", "data-owner"))}`);
            await retype(one, page1, B);
            await addOwner(one, page1, TWO);
            const making = counted(one);
            await create(one, page1, B);
            const mine = await rowOf(page1, B);
            const made7 = await costs(one, making, { pushes: 1 }, "Create account");
            // (One row a name: the refused one it was sent in place of is gone.)
            check((await page1.locator(`#accounts [data-account="${TWO}"]`).count()) === 0, `the refused row of ${TWO} is still on the list`);
            await until(`${ONE}'s list saying that one is invited to ${B}`, async () => (await rowSays(mine)).runs === "You · 1 invited");
            // TWO'S PAGE, WHICH NOBODY TOUCHED: the invitation comes by itself.
            const invite = page2.locator(`#invites [data-invite="${B}"]`);
            await invite.waitFor({ state: "visible", timeout: T });
            check(!page2.isDetached() && frameOf(two.page, APP) === page2, `${TWO}'s page was loaded again`);
            const decline = invite.locator(`button[aria-label="Decline @${B}"]`);
            await inView(two.page, decline, "Decline");
            const before = counted(two);
            await press(two, two.page, page2, decline, `Invitations: Decline @${B}`);
            await until(`the invitation of ${B} gone from ${TWO}'s page`, async () => (await invite.count()) === 0);
            const cost = await costs(two, before, { pushes: 1 }, "Decline");
            check((await page2.locator(`#accounts [data-account="${B}"]`).count()) === 0, `${B} is among ${TWO}'s accounts`);
            check((await page2.locator("#invites [data-invite]").count()) === 0, `${TWO}'s page still shows an invitation: ${JSON.stringify(await names(page2, "#invites [data-invite]", "data-invite"))}`);
            // ON ONE'S PAGE NOBODY IS INVITED ANY MORE, by itself; the account is as it was made.
            await until(`${ONE}'s list saying that ${B} is ${ONE}'s alone`, async () => (await rowSays(mine)).runs === "Only you");
            const theirs = await rowSays(mine);
            check(same(theirs, { runs: "Only you", waits: [], leads: `/#/${B}/people` }), `${ONE}'s list says of ${B}: ${JSON.stringify(theirs)}`);
            const record = await recordOf(page1, B);
            check(same(record, { members: [`${ONE}:approve`], invited: [], needed: 1, approvers: 1, control: 1, public: false }), `the record of ${B}, read as ${ONE}: ${JSON.stringify(record)}`);
            await shot(two, two.page, "7-declined");
            return `${ONE}, by "Edit", made ${B}: ${made7}; Decline: ${cost}; ${TWO}'s list shows no invitation; ${ONE}'s list: ${B} "${theirs.runs}"`;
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
            check((await page2.locator(`#accounts [data-account="${B}"]`).count()) === 0, `${B} is among ${TWO}'s accounts`);
            // THE CHAIN, asked directly, as an account nobody invited.
            const direct = await pushAsProducer([{ sender: producer, service: APP, method: "acceptInvite", data: { account: A } }]);
            check(direct.code !== 0 && /no such invite/.test(direct.said), `the chain took acceptInvite(${A}) from ${producer}: ${words(direct.said).slice(-300)}`);
            const after = await recordOf(page1, A);
            check(same(after.members, sorted([`${ONE}:approve`, `${TWO}:approve`])) && after.needed === 2, `the record of ${A} after it: ${JSON.stringify(after)}`);
            return `${TWO}, of ${B}: "${asked.error}" (${cost}); ${producer}, of ${A}, from the command line: refused, "no such invite"; ${B}: ${record.members.join(", ")}; ${A}: ${after.members.join(", ")}`;
        });

    if (stopAt >= 9)
        await step(two, `9. an invitation taken back is gone for the person invited, by itself (no page offers the press: ${producer}, from the command line, makes ${C}, invites ${TWO}, takes it back)`, async () => {
            const made9 = await pushAsProducer([{ sender: producer, service: APP, method: "newAccount", data: { name: C, needed: 1, control: 1, invited: [{ person: TWO, level: APPROVE }] } }]);
            check(made9.code === 0, `${producer} could not make ${C}: ${words(made9.said).slice(-300)}`);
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
            check((await page2.locator(`#accounts [data-account="${C}"]`).count()) === 0, `${C} is among ${TWO}'s accounts`);
            // WHAT WAS TAKEN BACK CANNOT BE ACCEPTED.
            const asked = await askPlugin(page2, "accept_invite", { account: C }, TWO);
            check(!asked.ok && /no such invite/.test(asked.error), `${TWO} accepting what was taken back: ${JSON.stringify(asked)}`);
            const level = await reads(APP, "mayAct", { role: C, person: TWO });
            check(level === 0, `the chain says ${TWO} may act as ${C} at level ${JSON.stringify(level)}`);
            const cost = await costs(two, before, { pushes: 1, refused: 1 }, "the invitation taken back, then asked for");
            await shot(two, two.page, "9-withdrawn");
            return `shown: ${shown.account} from ${shown.by}; taken back: gone from ${TWO}'s page by itself; accepting it then: "${asked.error}" (${cost}); the chain: ${TWO} may not act as ${C}`;
        });

    // (Step 10 is the walk's last line, below: every press of it, and every request.)
    if (stopAt >= 11)
        await step(two, `11. THE APP'S BARE ADDRESS LEADS TO THE LIST AND ADDS NO STEP OF HISTORY: with Resources in front, ${TWO} goes to Home's address of the app with nothing after it; the list is under the dock; the browser's Back leads to Resources, never to the bare address again`, async () => {
            // (Another app in front first, so that where Back leads can be told from where it must not.)
            await fromAccountMenu(two, "#me-fuel", RESOURCES, 'the account menu: "Fuel"');
            const was = await until("Home's address of Resources", async () => (new URL(two.page.url()).pathname.startsWith(`/@${RESOURCES}`) ? new URL(two.page.url()).pathname : undefined));
            const before = counted(two);
            // THE ADDRESS ITSELF: no page links to it (the app's own links name a page of it). A bookmark, or typed.
            await two.page.goto(`${HOME}/@${APP}/`, { waitUntil: "domcontentloaded" });
            const list = await until("the list under the dock", async () => {
                const frame = frameOf(two.page, APP);
                return frame && at(frame, "") && (await frame.locator('#page[data-at="some"], #page[data-at="none"]').count()) > 0 ? frame : undefined;
            });
            await rowOf(list, A);
            await homeAt(two, `/@${APP}${FIRST}`, undefined, "Home's address naming the list");
            await shot(two, two.page, "11-list");
            // BACK, the browser's own: where TWO was before. (From the bare address TWO would be on the list again.)
            await two.page.goBack({ waitUntil: "domcontentloaded" });
            await homeAt(two, was, undefined, "Back leading to Resources");
            await until(`Home as ${TWO}, with Resources in front`, async () => {
                const state = await homeState(two.page);
                if (state.account !== TWO || state.active !== RESOURCES) throw new Error(`Home says ${JSON.stringify(state)}`);
                return true;
            });
            const cost = await costs(two, before, { pushes: 0 }, "the bare address, and Back");
            await shot(two, two.page, "11-back");
            return `from ${was}: ${HOME}/@${APP}/ shows the list at /@${APP}${FIRST}; Back: ${new URL(two.page.url()).pathname}, Resources in front; ${cost}`;
        });
    if (stopAt >= 12)
        await step(one, `12. THE ACCOUNT MADE BY THE ONE ROW IS IN THE MENU'S LIST, AND ITS ROW ENTERS IT: Home's account menu lists the accounts ${ONE} is in (${OWN} among them) and no other; ONE press of the row of ${OWN}, nothing signed: Home goes on as ${OWN}; the page of ${ONE}'s accounts stays ${ONE}'s; an app opened then is told ${OWN}`, async () => {
            check((await homeState(one.page)).role === null, `Home is in a role before the press: ${JSON.stringify((await homeState(one.page)).role)}`);
            const menu = await accountMenu(one);
            const row = menu.locator(`[data-role-enter="${OWN}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            // THE MENU'S LIST: the accounts ONE is in (the one of their own, the two made with others, the one ONE
            // was invited to and accepted), and no other: not one somebody else alone is in.
            const listed = sorted(await names(menu, "[data-role-enter]", "data-role-enter"));
            check(same(listed, sorted([OWN, A, B, D])), `the menu lists ${JSON.stringify(listed)}`);
            const said = words(await row.innerText());
            await inView(one.page, row, `the menu's row of ${OWN}`);
            const before = counted(one);
            await press(one, one.page, one.page, row, `the account menu: the row of ${OWN}`);
            const role = await until(`Home in use as ${OWN}`, async () => {
                const st = await homeState(one.page);
                return st.role?.account === OWN ? st.role : undefined;
            });
            check(same(role.path, [ONE, OWN]), `the path in use is ${JSON.stringify(role.path)}`);
            const bar = words(await one.page.locator("#me").innerText());
            check(bar.includes(ONE) && bar.includes(OWN), `Home's bar says "${bar}"`);
            check((await one.page.locator("#role-left").count()) === 0, "Home says the role was left");
            // THE PAGE IN FRONT is the account's own auth service's, which acts for the PERSON whatever account is
            // in use (Home roles-core.ts `shownAccount`): it is told the person, and the accounts on it are theirs.
            const mine = await until(`the page of ${ONE}'s accounts, told ${ONE}`, async () => {
                const now = frameOf(one.page, APP);
                return now && (await toldTo(now)) === ONE ? now : undefined;
            });
            await rowOf(mine, OWN);
            // NOT A LABEL: an app the person opens now is told the ACCOUNT by the network's library, which is what
            // every app asks who is signed in.
            const profile = await fromHomeScreen(one, "profiles", 'the home screen: "Profile"');
            const told = await toldTo(profile);
            check(told === OWN, `Profile, opened as ${OWN}, is told ${told}`);
            const cost = await costs(one, before, { pushes: 0 }, `the row of ${OWN}, and Profile opened`);
            await shot(one, one.page, "12-as-the-account");
            return `the menu lists ${listed.join(", ")}; the row of ${OWN} says "${said}"; ${cost}; Home: in use ${role.account}, path ${role.path.join(" › ")}; the bar: "${bar}"; the page of ${ONE}'s accounts is told ${ONE}; Profile is told ${told}`;
        });

    if (stopAt >= 13)
        await step(one, `13. THE WAY BACK: the account menu's "← Return to @${ONE}", ONE press, nothing signed: Home is ${ONE}'s again, and the app in front is loaded anew and told ${ONE}`, async () => {
            const before = counted(one);
            const menu = await accountMenu(one);
            const back = menu.locator("#role-return");
            check(words(await back.innerText()) === `← Return to @${ONE}`, `the way back says "${words(await back.innerText())}"`);
            await inView(one.page, back, "Return");
            const shown = frameOf(one.page, "profiles");
            await press(one, one.page, one.page, back, "the account menu: Return");
            await until(`Home in use as ${ONE}`, async () => {
                const st = await homeState(one.page);
                return st.role === null && st.account === ONE;
            });
            const profile = await until("Profile, loaded anew", async () => {
                const now = frameOf(one.page, "profiles");
                return now && now !== shown ? now : undefined;
            });
            const told = await toldTo(profile);
            check(told === ONE, `Profile, after the return, is told ${told}`);
            const bar = words(await one.page.locator("#me").innerText());
            check(!bar.includes(OWN), `Home's bar still says "${bar}"`);
            const cost = await costs(one, before, { pushes: 0 }, "Return");
            await shot(one, one.page, "13-returned");
            return `${cost}; the bar: "${bar}"; Profile is told ${told}`;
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
