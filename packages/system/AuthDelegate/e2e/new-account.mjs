// "NEW ACCOUNT" ON A NODE, WALKED AS A PERSON WOULD: one engine a run (ENGINE=chromium|webkit), one person, who
// enters by the network's front page and does everything from Home.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with no test flag, its vault
// unlocked by the admin's passkey, every visitor signs in, sign-up open). Nothing is set up from the command line.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  the person signs up by passkey and is in Home (ONE passkey made, at the vault's page)
//   2  Home's account menu has "＋ New account"; pressed, the dock shows auth-delg's page: one form, one primary
//      action, the person named as the owner
//   3  a name typed and ONE press of "Create account" is ONE transaction of the person's and no passkey prompt; the
//      page says the account was made and whose it is; THE CHAIN says so too (the accounts service: it exists under
//      auth-delg; auth-delg: its owner is the person)
//   4  "Switch to it", ONE press, nothing signed: Home goes on AS THE ACCOUNT. Not a label: Home's own state names
//      it, the bar says it, the page that asked is loaded anew (auth-delg's page acts for the person and is told
//      the person, as the account's own auth service is), and AN APP OPENED THEN (Profile, by its icon on Home's home screen)
//      IS TOLD THE ACCOUNT by the network's library, which is what every app asks
//   5  the account menu's "← Return to @<person>": Home is the person's again, and the app in front is loaded anew
//      and told the person
//   6  the menu lists the owned account under the person's accounts: its row enters it, and "Return" leaves it
//   7  A NAME THAT IS TAKEN is refused in the page's words ("The name … is already taken. Choose another."), the
//      form stays with what was typed, and nothing was made: the first account's owner is who it was
//   8  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// A PRESS IS COUNTED: before each, the transactions the browser has pushed and the requests made of the passkey are
// noted, and the step says how many of each the press cost (`costs`). Any other number fails the step.
//
// FAULTS IT IS HELD AGAINST (planted in the page, the plugin or Home as INSTALLED ON THE CHAIN; the walk must fail
// at the step named): see the walk's notes in the pull request.
//
//   [ENGINE=webkit] [STOP=<step number>] node new-account.mjs
import { ROOT } from "../../MultiAuth/ui/e2e/chain-lib.mjs";
import {
    ENGINE, T, accountMenu, check, closeBrowser, costs, counted, counts, frameOf, freeName, fromAccountMenu, fromHomeScreen, homeState, inView, notes, onePrimary, person, plainWords, press, reads, red, reds, tally,
    refusedNames, shot, signUp, step, toldTo, type, until, words,
} from "../../MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore

const APP = "auth-delg";
/** The form's line that says whose the new account will be: its label and the account named (the picture beside it is no word). */
const ownerLine = async (frame) => `${words(await frame.locator("#owner .label").innerText())} ${words(await frame.locator("#owner .account-name").innerText())}`;
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
let one;
try {
    const ONE = freeName("w1"), OWNED = freeName("ow"); // prettier-ignore
    console.log(`the walk: ${ENGINE}; ${ONE} makes ${OWNED} at https://home.${ROOT}`);
    one = await person("one", { width: 1280, height: 800 });
    let frame;
    /** auth-delg's page under the dock with its form up, in another document than `not`; it is told `user`, or the step fails. */
    const authPage = async (user, not) => {
        const f = await until("auth-delg's page, loaded anew", async () => {
            const now = frameOf(one.page, APP);
            return now && now !== not && (await now.locator("#new-account #handle").isVisible()) ? now : undefined;
        });
        const told = await toldTo(f);
        check(told === user, `auth-delg's page, loaded anew, is told ${told}, not ${user}`);
        return f;
    };
    /** The page of `app` that `open` brings up, once the network's library has told it who is signed in: that is `user`, or the step fails. */
    const toldAs = async (app, user, open) => {
        const f = await open();
        const told = await toldTo(f);
        check(told === user, `${app}'s page is told ${told}, not ${user}`);
        return f;
    };

    await step(one, `1. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));

    if (stopAt >= 2)
        await step(one, '2. Home\'s account menu: "＋ New account" opens auth-delg\'s page in the dock: one form, one primary action, the owner named', async () => {
            const menu = await accountMenu(one);
            const row = menu.locator("#me-make-owned");
            // (THE ROW IS THERE ONCE THE CHAIN HAS SAID WHERE ITS SERVICE'S ACCOUNT STANDS, which Home asks when it
            // starts as the person: it is waited for until it is drawn, and looked at only then. No pause.)
            await row.waitFor({ state: "visible", timeout: T });
            await inView(one.page, row, 'the menu\'s row "New account"');
            check(words(await row.innerText()) === "＋ New account", `the row says "${words(await row.innerText())}"`);
            frame = await fromAccountMenu(one, "#me-make-owned", APP, 'the account menu: "＋ New account"');
            await frame.locator("#new-account #handle").waitFor({ state: "visible", timeout: T });
            check(new URL(frame.url()).pathname === "/new.html", `the dock shows ${frame.url()}`);
            check(words(await frame.locator("#new-account h1").innerText()) === "New account", `the page's title is "${words(await frame.locator("#new-account h1").innerText())}"`);
            const owner = await ownerLine(frame);
            check(owner === `Owned by @${ONE}`, `the owner's line says "${owner}"`);
            await onePrimary(frame, "#card", "create");
            check(await frame.locator("#create").isDisabled(), "Create account can be pressed with no name typed");
            await inView(one.page, frame.locator("#create"), "Create account");
            await plainWords(one, frame, "New account, the form");
            await shot(one, one.page, "2-form");
            return `at ${new URL(frame.url()).host}${new URL(frame.url()).pathname}; "${owner}"`;
        });

    if (stopAt >= 3)
        await step(one, `3. the name typed, ONE press of "Create account": one transaction, no prompt; the page and the chain say ${OWNED} is ${ONE}'s`, async () => {
            await type(one, one.page, frame, "#handle", OWNED, "New account: the name");
            check((await frame.locator("#handle").inputValue()) === OWNED, `the field holds "${await frame.locator("#handle").inputValue()}"`);
            check((await frame.locator('#handle-needs [data-met="false"]').count()) === 0, "a mark of the name is not met");
            const before = counted(one);
            check((await reads("accounts", "exists", { name: OWNED })) === false, `${OWNED} exists before it is made`);
            await press(one, one.page, frame, "#create", "New account: Create account");
            await frame.locator("#created").waitFor({ state: "visible", timeout: T });
            const cost = await costs(one, before, { pushes: 1 }, "Create account");
            check(words(await frame.locator("#created h1").innerText()) === "Account created", `the page says "${words(await frame.locator("#created h1").innerText())}"`);
            check((await frame.locator("#created-row").getAttribute("data-account")) === OWNED, "the page names another account as made");
            const row = words(await frame.locator("#created-row").innerText());
            check(row.includes(`@${OWNED}`) && row.includes(`Owned by @${ONE}`), `the made account's row says "${row}"`);
            await onePrimary(frame, "#card", "switch");
            await inView(one.page, frame.locator("#switch"), "Switch to it");
            // THE CHAIN, asked beside the page: the account is there, under auth-delg, and its owner is the person.
            const account = await reads("accounts", "getAccount", { name: OWNED });
            check(account?.authService === APP, `the accounts service says of ${OWNED}: ${JSON.stringify(account)}`);
            const owner = await reads(APP, "getOwner", { owner: OWNED });
            check(owner === ONE, `auth-delg says the owner of ${OWNED} is ${JSON.stringify(owner)}`);
            await plainWords(one, frame, "New account, made");
            await shot(one, one.page, "3-made");
            return `${cost}; the page: "${row}"; the chain: auth service ${account.authService}, owner ${owner}`;
        });

    if (stopAt >= 4)
        await step(one, `4. "Switch to it", one press, nothing signed: Home goes on as ${OWNED}; the page that asked is loaded anew; an app opened then is told ${OWNED}`, async () => {
            check((await homeState(one.page)).role === null, `Home is in a role before the press: ${JSON.stringify((await homeState(one.page)).role)}`);
            check((await toldTo(frame)) === ONE, `the page is told ${await toldTo(frame)} before the press`);
            const before = counted(one);
            const asked = frame;
            await press(one, one.page, frame, "#switch", "Account created: Switch to it");
            const pressed = Date.now();
            const role = await until(`Home in use as ${OWNED}`, async () => {
                const st = await homeState(one.page);
                return st.role?.account === OWNED ? st.role : undefined;
            });
            check(JSON.stringify(role.path) === JSON.stringify([ONE, OWNED]), `the path in use is ${JSON.stringify(role.path)}`);
            const bar = words(await one.page.locator("#me").innerText());
            check(bar.includes(ONE) && bar.includes(OWNED), `Home's bar says "${bar}"`);
            // THE PAGE THAT ASKED IS LOADED ANEW: another document in the dock (the one that asked is gone, and the
            // screen of what it made with it). It is the account's own auth service's page, which acts for the
            // PERSON whatever account is in use (Home roles-core.ts `shownAccount`): it is told the person.
            frame = await authPage(ONE, asked);
            const again = ((Date.now() - pressed) / 1000).toFixed(1);
            check(asked.isDetached(), "the document that asked is still in the dock");
            check((await one.page.locator("#role-left").count()) === 0, "Home says the role was left");
            // NOT A LABEL: an app the person opens now is told the ACCOUNT by the network's library, which is what
            // every app asks who is signed in.
            const profile = await toldAs("profiles", OWNED, () => fromHomeScreen(one, "profiles", 'the home screen: "Profile"'));
            const cost = await costs(one, before, { pushes: 0 }, "Switch to it, and Profile opened");
            await shot(one, one.page, "4-switched");
            return `${cost}; Home: in use ${role.account}, path ${role.path.join(" › ")}; the bar: "${bar}"; auth-delg's page, loaded anew ${again} s after the press, is told ${await toldTo(frame)}; Profile is told ${await toldTo(profile)}`;
        });

    if (stopAt >= 5)
        await step(one, `5. the account menu's "Return": Home is ${ONE}'s again, and the app in front is loaded anew and told ${ONE}`, async () => {
            const before = counted(one);
            const menu = await accountMenu(one);
            const back = menu.locator("#role-return");
            check(words(await back.innerText()) === `← Return to @${ONE}`, `the way back says "${words(await back.innerText())}"`);
            const shown = frameOf(one.page, "profiles");
            await press(one, one.page, one.page, back, "the account menu: Return");
            await until(`Home in use as ${ONE}`, async () => (await homeState(one.page)).role === null && (await homeState(one.page)).account === ONE);
            const profile = await toldAs("profiles", ONE, () => until("Profile, loaded anew", async () => (frameOf(one.page, "profiles") !== shown ? frameOf(one.page, "profiles") : undefined)));
            const bar = words(await one.page.locator("#me").innerText());
            check(!bar.includes(OWNED), `Home's bar still says "${bar}"`);
            const cost = await costs(one, before, { pushes: 0 }, "Return");
            return `${cost}; the bar: "${bar}"; Profile is told ${await toldTo(profile)}`;
        });

    if (stopAt >= 6)
        await step(one, `6. the menu lists ${OWNED} among ${ONE}'s accounts: its row enters it, and "Return" leaves it`, async () => {
            const before = counted(one);
            const menu = await accountMenu(one);
            const row = menu.locator(`[data-role-enter="${OWNED}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            const said = words(await row.innerText());
            let shown = frameOf(one.page, "profiles");
            await press(one, one.page, one.page, row, `the account menu: the row of ${OWNED}`);
            await until(`Home in use as ${OWNED}`, async () => (await homeState(one.page)).role?.account === OWNED);
            await toldAs("profiles", OWNED, () => until("Profile, loaded anew", async () => (frameOf(one.page, "profiles") !== shown ? frameOf(one.page, "profiles") : undefined)));
            shown = frameOf(one.page, "profiles");
            await press(one, one.page, one.page, (await accountMenu(one)).locator("#role-return"), "the account menu: Return");
            await until(`Home in use as ${ONE}`, async () => (await homeState(one.page)).role === null);
            await toldAs("profiles", ONE, () => until("Profile, loaded anew", async () => (frameOf(one.page, "profiles") !== shown ? frameOf(one.page, "profiles") : undefined)));
            return `${await costs(one, before, { pushes: 0 }, "the row, and Return")}; the row says "${said}"`;
        });

    if (stopAt >= 7)
        await step(one, `7. a name that is taken (${OWNED}) is refused in the page's words; the form stays; nothing was made`, async () => {
            frame = await fromAccountMenu(one, "#me-make-owned", APP, 'the account menu: "＋ New account"');
            await frame.locator("#new-account #handle").waitFor({ state: "visible", timeout: T });
            await type(one, one.page, frame, "#handle", OWNED, "New account: the name, again");
            const before = counted(one);
            await press(one, one.page, frame, "#create", "New account: Create account");
            const problem = frame.locator("#new-account #problem");
            await problem.waitFor({ state: "visible", timeout: T });
            const said = words(await problem.innerText());
            check(said === `The name ${OWNED} is already taken. Choose another.`, `the page says "${said}"`);
            await inView(one.page, problem, "the refusal");
            check((await frame.locator("#created").count()) === 0, "the page says an account was made");
            check((await frame.locator("#handle").inputValue()) === OWNED, `the field holds "${await frame.locator("#handle").inputValue()}" after the refusal`);
            await onePrimary(frame, "#card", "create");
            // (The chain itself refuses a name that exists: the press is one transaction, pushed and refused.)
            const cost = await costs(one, before, { pushes: 1, refused: 1 }, "Create account, for a name that is taken");
            const owner = await reads(APP, "getOwner", { owner: OWNED });
            check(owner === ONE, `auth-delg says the owner of ${OWNED} is ${JSON.stringify(owner)} after the refused press`);
            await shot(one, one.page, "7-taken");
            return `"${said}"; ${cost}; the chain: the owner of ${OWNED} is still ${owner}`;
        });
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    if (one?.outside.length) red(one.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(one.outside)].slice(0, 5).join(", ")}`);
    const cost = one ? await tally(one).catch((e) => `not counted: ${e?.message ?? e}`) : "";
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 8. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    console.log(`cost [${ENGINE}] ${cost}`);
    console.log(`new-account walk ${ENGINE}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
