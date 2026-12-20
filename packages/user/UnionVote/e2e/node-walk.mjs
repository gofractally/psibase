// UNION VOTE'S PAGES ON A NODE, WALKED AS TWO MEMBERS WOULD: one engine a run (ENGINE=chromium|webkit), two people
// with a browser profile and a passkey each, who enter by the network's front page and do everything from Home.
// ONE OF THE TWO HAS A NAME THAT IS STORED HASHED, and so has one of the two unions (gofractally/psibase#2718): the
// union's record names every account by the text of its NUMBER, which for such a name is `#` and thirteen
// characters and never the name, and the pages are to say the same to both people in both unions.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with no test flag, its vault
// unlocked by the admin's passkey, every visitor signs in, sign-up open), with the UnionVote package installed (it
// is no part of the set such a chain boots from). What a person is, how a press is made and what is counted are
// that folder's (walk-lib.mjs): nothing of them is written a second time here.
//
// WHAT THE COMMAND LINE DOES, and why. NO PAGE MAKES A UNION: an account becomes one by sending `setUnion` and
// selecting the service itself, and no page offers either. So the two unions, and a third member that never votes,
// are accounts the producer's account makes and owns (auth-delg), and sets up as their owner, after the two people
// have signed up. Each union: the two people with 2 votes each and the third member with 5, so that nothing the
// two do passes a motion. Everything else is a press.
// Two things that set-up needs on a chain that bills: an account that sends pays for it, so each of the two is
// GIVEN FUEL by the producer first (100.0000 of the network's token); and who answers for an account is changed
// with its owner's OWNER key (auth-sig's rule for `accounts::setAuthServ`), so that one transaction carries it.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"), for the member whose name is hashed first:
//   1  both sign up by passkey and are in Home; the command line makes the two unions
//   then for each of the two:
//   2  Union Vote is added in the App Store's list ("Add": one transaction) and opened by its icon on Home's home
//      screen: its page is under the dock and is told the person. THE APP'S OWN CLIENT PLUGIN ANSWERS THERE
//      (`unions`, asked from the page's own document)
//   3  "Your unions" lists both unions, each with the 2 votes the person holds
//   4  the row of the union whose name is hashed opens that union's page; the person's own row is marked "you",
//      with 2 votes, and the head says who is voting
//   5  the way back, and the same for the union whose name reads back
//   then
//   6  the readable member acts as the hashed union (a row of Home's account menu), saves a display name in
//      Profile, and UNION VOTE'S QUESTION comes up; Continue, with the yes taken off: one transaction of the
//      person's, a motion. THE QUESTION SAYS THE MEMBER'S VOTES ("Vote yes with <name>'s 2 votes …", "<name> holds
//      2 of 9 votes; a motion passes at 5.")
//   7  the hashed member the same, as the readable union: the question says the same of it, and never that it
//      "is not a member" (Home tells that page the member by its name; the record names it `#…`)
//   8  the hashed member: "Waiting for your vote" lists both motions; the other's (in the hashed union) opened:
//      their own row is "you", "Vote yes" is one transaction, the page says what they voted with how many votes,
//      and the record has their yes; the way back to the union is that union's page
//   9  the readable member the same, on the hashed member's motion (in the readable union)
//  10  the hashed member opens their own motion: "Withdraw this motion" is theirs, one transaction, "Withdrawn"
//  11  the readable member the same
//  12  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// A PRESS IS COUNTED: before each, the transactions the person's browser has pushed and the requests made of their
// passkey are noted, and the step says how many of each the press cost (`costs`). Any other number fails the step.
//
// WHAT WALK-LIB IT NEEDS: the one that opens an app by its icon on Home's home screen (`fromHomeScreen`).
//
//   [ENGINE=webkit] [VIEW=phone] [GO_ON=1] node node-walk.mjs
//
// (VIEW: both people's windows are a desk's, 1280x800, or with VIEW=phone a phone's, 390x844. GO_ON=1: a failed step
// does not end the walk, so that one run against a faulty package says every step it fails.)
import { ROOT, cli, handOff, keeper, pushAsProducer } from "../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import {
    ENGINE, T, accountMenu, askPlugin, check, closeBrowser, costs, counted, counts, frameOf, fromHomeScreen, homeScreen, homeState, note, notes, person, press, red, reds, refusedNames, shot, signUp, step, tally, toldTo,
    type, until, words,
} from "../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore
import { isHashed, kindOf, numberText } from "../../Tokens/ui/e2e/names.mjs";

const APP = "union-vote";
const STORE = "appstore";
const PROFILE = "profiles";
/** The votes each of the two people holds in each union, and the third member's: 4 of 9 never pass a motion. */
const VOTES = 2;
const THIRD = 5;
/** Both people's windows: a desk's, or a phone's (VIEW=phone). */
const VIEW = process.env.VIEW === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 800 };
const from = Date.now();
const hand = handOff();
const producer = hand.chain.producer;
/** The fuel each union is given, in the smallest unit of the network's token: 100.0000. */
const FUEL = 1_000_000;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
/**
 * A free name OF THE KIND ASKED FOR (Tokens ui/e2e/names.mjs: the tree's own coder says which a name is), with a
 * digit, `length` characters: drawn until one is of that kind, so that a run does not differ from the next by the
 * kind of its names.
 */
const named = (prefix, length, hashed) => {
    for (let i = 0; i < 10000; i += 1) {
        const name = `${prefix}${letters(length - prefix.length - 2)}${Math.floor(Math.random() * 90) + 10}`;
        if (isHashed(name) === hashed) return name;
    }
    throw new Error(`no ${hashed ? "hashed" : "readable"} name was found under ${prefix} in 10000 tries`);
};
/** An account of the walk's: its name, and the text of its number, which is what the union's record writes. */
const account = (name) => ({ name, text: numberText(name) });
/** Whether a page's `written` is that account: a page may write an account by its name or by the text of its number, and both are the account. */
const is = (account, written) => written === account.name || written === account.text;

/** Union Vote's record, asked of its query service by the keeper: beside the pages, never instead of them. */
const record = async (query) => {
    const said = await keeper({ cmd: "ask", service: APP, target: "/graphql", method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
    check(said.status === 200, `Union Vote's query service answered ${said.status}: ${words(said.text).slice(0, 300)}`);
    const answer = JSON.parse(said.text);
    check(!answer.errors?.length, `Union Vote's query service: ${JSON.stringify(answer.errors ?? null).slice(0, 300)}`);
    return answer.data;
};
const MOTION = "id account proposer title state yes no total votes { member yes votes } notVoted { account }";

/**
 * A THING OF A PAGE UNDER THE DOCK IS SCROLLED TO AS A PERSON SCROLLS (a wheel, over the middle of what Home shows
 * under its bar) until it is whole in the window. Nothing is checked of it here: a thing that did not come into
 * sight is said by the press that follows (walk-lib's `press`: "NOT IN THE WINDOW").
 */
const intoSight = async (page, loc) => {
    for (let n = 0; n < 12; n += 1) {
        const box = await loc.boundingBox().catch(() => null);
        if (!box) return;
        const stage = await page.evaluate(() => {
            const r = document.getElementById("stage").getBoundingClientRect();
            return { top: Math.max(r.top, 0), bottom: Math.min(r.bottom, innerHeight), x: r.left + r.width / 2 };
        });
        if (box.y >= stage.top && box.y + box.height <= stage.bottom) return;
        await page.mouse.move(stage.x, (stage.top + stage.bottom) / 2);
        await page.mouse.wheel(0, box.y + box.height / 2 - (stage.top + stage.bottom) / 2);
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    }
};
/** A press on a thing of the page in `scope` (Home's own page, or a frame under the dock), scrolled to first. */
const pressAt = async (p, scope, selector, what) => {
    const loc = scope.locator(selector).first();
    await loc.waitFor({ state: "visible", timeout: T });
    await intoSight(p.page, loc);
    return press(p, p.page, scope, loc, what);
};

// ------------------------------------------------------------------ Union Vote's pages, read as a person reads them
/** Union Vote's frame under the dock once `ready` says its page is the one waited for. */
const pageOf = (p, what, ready) =>
    until(what, async () => {
        const frame = frameOf(p.page, APP);
        return frame && (await ready(frame)) ? frame : undefined;
    });
/** Which of Union Vote's pages the frame shows: "start", "union <account>", "motion <id>", or the page's words where it is none of them. */
const shown = (frame) =>
    frame.evaluate(() => {
        const body = document.querySelector("#page .uv-body");
        if (!body) return "";
        if (body.dataset.waiting !== undefined) return "start";
        if (body.dataset.union !== undefined) return `union ${body.dataset.union}`;
        if (body.dataset.motion !== undefined) return `motion ${body.dataset.motion}`;
        return `other: ${body.textContent.replace(/\s+/g, " ").trim().slice(0, 200)}`;
    });
/** The members' rows of a union's or a motion's page: each account, its votes, whether it is marked as the reader's, and what its mark says. */
const rowsOf = (frame) =>
    frame.locator(".uv-rows .uv-row").evaluateAll((rows) =>
        rows.map((row) => ({ member: row.dataset.member, votes: row.querySelector(".uv-w")?.firstChild?.textContent ?? "", mine: row.classList.contains("mine"), mark: row.querySelector(".uv-who i")?.textContent ?? "", vote: row.dataset.vote ?? "" })),
    );
/** The head's line of who is voting ("Voting as <name> · 2 votes"), or "" where the head has none. */
const votingAs = async (frame) => words(await frame.locator("header.uv-top .uv-as").innerText().catch(() => ""));

let hashed, readable;
try {
    const H = account(named("uh", 8, true)), R = account(named("ur", 8, false)); // prettier-ignore
    const UH = account(named("ub", 10, true)), UR = account(named("ua", 10, false)), THIRD_MEMBER = account(named("um", 10, false)); // prettier-ignore
    console.log(`the walk: ${ENGINE}, windows of ${VIEW.width}x${VIEW.height}; at https://home.${ROOT}`);
    for (const name of [H.name, R.name, UH.name, UR.name, THIRD_MEMBER.name]) console.log(`  ${kindOf(name)}`);
    hashed = await person("hashed", VIEW);
    readable = await person("readable", VIEW);
    const people = [
        { p: hashed, ...H, kind: "the member whose name is hashed" },
        { p: readable, ...R, kind: "the member whose name reads back" },
    ];
    const [MH, MR] = people;

    /** Union Vote's page in front and at its first page, by presses: the app's icon where another app is in front, then the page's own ways back. */
    const toStart = async (m) => {
        const { p } = m;
        if ((await homeState(p.page)).active !== APP || !frameOf(p.page, APP)) await fromHomeScreen(p, APP, 'the home screen: "Union Vote"');
        for (let n = 0; n < 4; n += 1) {
            const frame = await pageOf(p, "a page of Union Vote", async (f) => (await shown(f)) !== "");
            const at = await shown(frame);
            if (at === "start") return frame;
            await pressAt(p, frame, "a.uv-back", `Union Vote, ${at.split(":")[0]}: the way back`);
            await pageOf(p, "the page the way back leads to", async (f) => {
                const now = await shown(f).catch(() => "");
                return now !== "" && now !== at;
            });
        }
        throw new Error("Union Vote's first page was not reached by the pages' ways back");
    };
    /** The union's page, opened by its row of "Your unions". */
    const openUnion = async (m, union) => {
        const { p } = m;
        const start = await toStart(m);
        await pressAt(p, start, `a.uv-item[data-union="${union.text}"], a.uv-item[data-union="${union.name}"]`, `"Your unions": the row of ${union.name}`);
        const frame = await pageOf(p, "the page the row leads to", async (f) => !["", "start"].includes(await shown(f).catch(() => "")));
        const at = await shown(frame);
        check(at.startsWith("union ") && is(union, at.slice(6)), `the row of ${union.name} (${union.text}) leads to "${at}", not to that union's page`);
        return frame;
    };
    /** A motion's page, opened by its row of "Waiting for your vote". */
    const openMotion = async (m, id) => {
        const { p } = m;
        const start = await toStart(m);
        await pressAt(p, start, `a.uv-item[data-motion="${id}"]`, `"Waiting for your vote": the row of motion ${id}`);
        return pageOf(p, `motion ${id}'s page`, async (f) => (await shown(f).catch(() => "")) === `motion ${id}`);
    };
    /** The reader's own row on the page in `frame`: the one row marked, which is the member's, with the votes the member holds. */
    const ownRow = async (m, frame, where) => {
        const rows = await rowsOf(frame);
        const marked = rows.filter((row) => row.mine || row.mark);
        check(marked.length === 1 && is(m, marked[0].member) && same([marked[0].votes, marked[0].mine, marked[0].mark], [String(VOTES), true, "you"]), `${where}: the rows marked as the reader's are ${JSON.stringify(marked)}, not the one of ${m.name} (${m.text}); all rows: ${JSON.stringify(rows.map((row) => row.member))}`);
        check(rows.filter((row) => is(m, row.member)).length === 1, `${where}: ${m.name} (${m.text}) is not on one row: ${JSON.stringify(rows.map((row) => row.member))}`);
        const head = await votingAs(frame);
        check(head === `Voting as ${m.name} · ${VOTES} votes`, `${where}: the head says "${head}"`);
        return `the row of ${marked[0].member} is marked "you"; the head: "${head}"`;
    };

    await step(hashed, `1a. ${H.name} signs up by passkey from the front page and is in Home`, () => signUp(hashed, H.name));
    await step(readable, `1b. ${R.name} signs up by passkey from the front page and is in Home`, () => signUp(readable, R.name));
    await step(hashed, `1c. the command line makes the unions ${UH.name} and ${UR.name}: the two people with ${VOTES} votes each, ${THIRD_MEMBER.name} with ${THIRD}`, async () => {
        // (Fuel is the billing service's to hold for an account: kind 31 of `vserver`.)
        const fuel = (account) => ({
            sender: producer,
            service: "tokens",
            method: "transfer",
            data: { token_id: hand.chain.tokenId, from: { trustee: producer, beneficiary: producer, kind: 0, tag: "0" }, to: { trustee: "vserver", beneficiary: account, kind: 31, tag: "0" }, amount: { value: FUEL }, memo: "fuel for a walk's union", data: "", flags: 0, terms: 0 },
        });
        const made = await pushAsProducer([
            { sender: producer, service: "auth-delg", method: "newNamed", data: { name: UH.name, owner: producer, mode: "requireNew" } },
            { sender: producer, service: "auth-delg", method: "newAccount", data: { name: UR.name, owner: producer, mode: "requireNew" } },
            { sender: producer, service: "auth-delg", method: "newAccount", data: { name: THIRD_MEMBER.name, owner: producer, mode: "requireNew" } },
            fuel(UH.text),
            fuel(UR.text),
        ]);
        check(made.code === 0, `the accounts were not made and given fuel: ${words(made.said).slice(-400)}`);
        const members = [{ account: H.text, votes: VOTES }, { account: R.text, votes: VOTES }, { account: THIRD_MEMBER.text, votes: THIRD }]; // prettier-ignore
        for (const union of [UH, UR]) {
            const set = await cli(
                ["push", "--sign", hand.keys.active, "--sign", hand.keys.owner, "--sequenced", "-"],
                JSON.stringify([
                    { sender: union.text, service: APP, method: "setUnion", data: { account: union.text, members, period: 259200 } },
                    { sender: union.text, service: "accounts", method: "setAuthServ", data: { authService: APP } },
                ]),
            );
            check(set.code === 0, `${union.name} was not made a union: ${words(set.said).slice(-400)}`);
            const told = await pushAsProducer([{ sender: producer, service: APP, method: "refresh", data: { account: union.text } }]);
            check(told.code === 0, `the registry was not told of ${union.name}: ${words(told.said).slice(-400)}`);
        }
        const { a, b } = await record(`query { a: union(account: "${UH.text}") { account totalVotes needed governed members { account votes } } b: union(account: "${UR.text}") { account totalVotes needed governed members { account votes } } }`);
        for (const [union, said] of [[UH, a], [UR, b]]) check(said?.governed === true && said.account === union.text && same(said.members.map((x) => [x.account, x.votes]).sort(), members.map((x) => [x.account, x.votes]).sort()), `the record of ${union.name}: ${JSON.stringify(said)}`); // prettier-ignore
        return `each has ${a.totalVotes} votes and passes a motion at ${a.needed}; the record writes them ${a.account} and ${b.account}`;
    });

    for (const m of people) {
        const { p } = m;
        await step(p, `2. ${m.kind} (${m.name}) adds Union Vote in the App Store's list and opens it by its icon; the app's client plugin answers in its page`, async () => {
            const { page } = p;
            await homeScreen(p);
            await press(p, page, page, `#track .slot[data-key="${STORE}"] .launch`, "the home screen: the App Store's icon");
            await page.waitForFunction(() => !document.getElementById("store-screen").hidden, null, { timeout: T });
            const add = `[data-store-app="${APP}"] .app-add`;
            await until('the store\'s list offers "Add" beside Union Vote', () => page.locator(add).count());
            const before = counted(p);
            await pressAt(p, page, add, 'the store\'s list: "Add" beside Union Vote');
            await page.waitForFunction((app) => document.querySelector(`[data-store-app="${app}"] .app-open`)?.textContent === "Open", APP, { timeout: T });
            const cost = await costs(p, before, { pushes: 1 }, '"Add"');
            await pressAt(p, page, "#store-back", 'the store\'s list: the way back ("Home")');
            const frame = await fromHomeScreen(p, APP, 'the home screen: "Union Vote"');
            await pageOf(p, "Union Vote's first page", async (f) => (await shown(f)) === "start");
            const told = await toldTo(frame);
            check(told === m.name, `Union Vote's page is told ${told}, not ${m.name}`);
            const unions = await askPlugin(frame, "unions");
            check(unions.ok && Array.isArray(unions.value), `the app's client plugin did not answer "unions" in its page: ${unions.error ?? JSON.stringify(unions.value)}`);
            await shot(p, page, "2-start");
            return `"Add": ${cost}; the page is told ${told}; the client plugin's "unions": ${JSON.stringify(unions.value.map((u) => `${u.account}, yours ${u.yours}`))}`;
        });
        await step(p, `3. ${m.name}: "Your unions" lists ${UH.name} and ${UR.name}, each with the ${VOTES} votes ${m.name} holds`, async () => {
            const frame = await toStart(m);
            const rows = await frame.locator("a.uv-item[data-union]").evaluateAll((all) => all.map((a) => [a.dataset.union, a.querySelector(".uv-chip")?.textContent ?? ""]));
            check(rows.length === 2 && [UH, UR].every((union) => rows.filter(([written, chip]) => is(union, written) && chip === `${VOTES} votes`).length === 1), `"Your unions" lists ${JSON.stringify(rows)}`);
            return JSON.stringify(rows);
        });
        for (const [n, union, kind] of [[4, UH, "is hashed"], [5, UR, "reads back"]]) // prettier-ignore
            await step(p, `${n}. ${m.name}: the row of the union whose name ${kind} (${union.name}) opens its page; ${m.name}'s own row is "you"`, async () => {
                const frame = await openUnion(m, union);
                const said = await ownRow(m, frame, `${union.name}'s page`);
                await shot(p, p.page, `${n}-union`);
                return said;
            });
    }

    /**
     * THE MEMBER ACTS AS THE UNION and saves a display name in Profile: what the union would send becomes a motion,
     * after Union Vote's own question. The motion's number, as the record has it.
     */
    /** The member's Home as the member again: Home's word that nothing was sent is closed, and the account menu's "Return" is pressed. */
    const leaves = async (m) => {
        const { p } = m;
        const { page } = p;
        if (await page.locator("#ask-role-close").isVisible().catch(() => false)) await pressAt(p, page, "#ask-role-close", "Home's word of what was not sent: Close");
        if (!(await homeState(page)).role) return;
        await accountMenu(p);
        await pressAt(p, page, "#panel-me.open #role-return", "the account menu: Return");
        await until(`Home in use as ${m.name} again`, async () => ((await homeState(page)).role === null ? true : undefined));
    };
    const moves = async (m, union) => {
        try {
            const moved = await movesAs(m, union);
            await leaves(m);
            return moved;
        } catch (e) {
            // (A step that failed leaves the member as themselves, so that the steps after it say their own.)
            await leaves(m).catch(() => {});
            throw e;
        }
    };
    const movesAs = async (m, union) => {
        const { p } = m;
        const { page } = p;
        const menu = await accountMenu(p);
        const offered = await until("the account menu's rows of accounts to act as", async () => {
            const rows = await menu.locator("[data-role-enter]").evaluateAll((all) => all.map((row) => row.dataset.roleEnter));
            return rows.length ? rows : undefined;
        });
        const row = offered.find((text) => text === union.name || text === union.text);
        check(row, `the account menu offers ${JSON.stringify(offered)} to act as, not ${union.name} (${union.text})`);
        await pressAt(p, page, `#panel-me.open [data-role-enter="${row}"]`, `the account menu: the row of ${union.name}`);
        const role = await until(`Home in use as ${union.name}`, async () => {
            const st = await homeState(page);
            return st.role && [union.name, union.text].includes(st.role.account) ? st.role : undefined;
        });
        const profile = await fromHomeScreen(p, PROFILE, 'the home screen: "Profile"');
        await profile.locator("#display-name:not([disabled])").waitFor({ state: "visible", timeout: T });
        await type(p, page, profile, "#display-name", `Union ${union.name}`, "Profile: the display name");
        await profile.locator("#save:not([disabled])").waitFor({ state: "visible", timeout: T });
        const before = counted(p);
        await pressAt(p, profile, "#save", "Profile: Save");
        const came = await until("Union Vote's question in Home's window, or Home's word that nothing was sent", async () => {
            const frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`https://${APP}.${ROOT}/ask.html`));
            if (frame) return { frame };
            const refused = await page.evaluate(() => (document.getElementById("ask-role")?.dataset.outcome === "refused" ? document.getElementById("ask-role").innerText : ""));
            return refused ? { refused } : undefined;
        });
        check(came.frame, `Union Vote asked nothing, and Home says: "${words(came.refused).slice(0, 500)}"`);
        const ask = came.frame;
        await ask.locator('[data-act="continue"]').waitFor({ state: "visible", timeout: T });
        const says = { head: words(await ask.locator(".uv-askhead").innerText()), yes: words(await ask.locator("label.uv-check").innerText()), fee: words(await ask.locator("form > .uv-fee").innerText()), title: await ask.locator("#title").inputValue() };
        note(p.tag, `UNION VOTE'S QUESTION, for ${m.kind} acting as ${union.name} (${union.text}): "${says.head}"; the yes: "${says.yes}"; under it: "${says.fee}"; the title offered: "${says.title}"`);
        await shot(p, page, `ask-${union.name}`);
        // (Moved without the member's yes: the vote is cast on the motion's own page, below.)
        await pressAt(p, ask, "label.uv-check input", "Union Vote's question: the yes that would go with it");
        check(!(await ask.locator("#vote-yes").isChecked()), "the yes is still set after the press that takes it off");
        await pressAt(p, ask, '[data-act="continue"]', "Union Vote's question: Continue");
        const refused = await until("the question answered", () =>
            page.evaluate(() => (document.getElementById("ask-role")?.dataset.outcome === "refused" ? (document.getElementById("ask-app")?.textContent ?? "refused") : !document.getElementById("ask-strip") ? "over" : undefined)),
        );
        check(refused === "over", `the send was refused: ${words(refused)}`);
        // (A word that ends "…" is of a thing still under way.)
        const status = await until("Profile's word of what came of the Save", async () => {
            const now = words(await profile.locator("#save-status").innerText());
            return now && !now.endsWith("…") ? now : undefined;
        });
        check(status.startsWith("Proposed for ") && status.endsWith("waiting for approval"), `Profile says "${status}"`);
        const cost = await costs(p, before, { pushes: 1 }, "Save as the union, and Continue");
        const { motionsOf } = await record(`query { motionsOf(account: "${union.text}") { ${MOTION} } }`);
        const open = motionsOf.filter((x) => x.state === "open");
        check(open.length === 1 && open[0].proposer === m.text && open[0].account === union.text && Number(open[0].yes) === 0 && open[0].title === says.title, `the record of ${union.name}'s open motions: ${JSON.stringify(open)}`);
        return { id: open[0].id, question: says, said: `Home in use as ${JSON.stringify(role.path)}; ${cost}; Profile: "${status}"; the record: motion ${open[0].id} "${open[0].title}", moved by ${open[0].proposer}` };
    };
    /**
     * UNION VOTE'S QUESTION SAYS THE MEMBER BY THE VOTES IT HOLDS. (Home tells that page the member by its NAME; the
     * union's record names it by the text of its number. A member whose name is hashed was told there that it "is not
     * a member", above the button that opened its motion.) Checked after the motion is made, so that the steps on the
     * motion still have one.
     */
    const questionSays = (m, union, says) => {
        const total = 2 * VOTES + THIRD;
        const want = { yes: `Vote yes with ${m.name}'s ${VOTES} votes as the motion opens`, fee: `Members vote by votes held. ${m.name} holds ${VOTES} of ${total} votes; a motion passes at ${Math.floor(total / 2) + 1}.` };
        check(says.yes === want.yes && says.fee === want.fee, `Union Vote's question tells ${m.name}, a member of ${union.name}: "${says.yes}" / "${says.fee}", not "${want.yes}" / "${want.fee}"`);
        return `the question: "${says.yes}"; "${says.fee}"`;
    };
    const motions = {};
    await step(readable, `6. ${MR.kind} (${R.name}) acts as the union whose name is hashed (${UH.name}): a Save in Profile is Union Vote's question, which says the member's votes, then one transaction, a motion`, async () => {
        const moved = await moves(MR, UH);
        motions.byReadable = moved.id;
        return `${questionSays(MR, UH, moved.question)}; ${moved.said}`;
    });
    await step(hashed, `7. ${MH.kind} (${H.name}) acts as the union whose name reads back (${UR.name}): the same`, async () => {
        const moved = await moves(MH, UR);
        motions.byHashed = moved.id;
        return `${questionSays(MH, UR, moved.question)}; ${moved.said}`;
    });

    /** The member votes yes on the other's motion, on its page, and reads what the page then says. */
    const votes = async (m, id, union) => {
        const { p } = m;
        check(id !== undefined, "there is no motion to vote on: the step that was to open it did not");
        const start = await toStart(m);
        const waiting = await start.locator("a.uv-item[data-motion]").evaluateAll((all) => all.map((a) => a.dataset.motion));
        const open = [motions.byHashed, motions.byReadable].filter((one) => one !== undefined).map(String);
        check(same([...waiting].sort(), [...open].sort()), `"Waiting for your vote" lists the motions ${JSON.stringify(waiting)}, not ${JSON.stringify(open)}`);
        let frame = await openMotion(m, id);
        const offered = (await frame.locator('[data-act="vote-yes"]').count()) === 1 && (await frame.locator('[data-act="vote-no"]').count()) === 1;
        check(offered, `motion ${id}'s page offers ${m.name} no vote; the rows marked as the reader's: ${JSON.stringify((await rowsOf(frame)).filter((row) => row.mine || row.mark).map((row) => row.member))}; the page: "${words(await frame.locator(".uv-body").innerText()).slice(0, 500)}"`);
        const own = await ownRow(m, frame, `motion ${id}'s page`);
        const before = counted(p);
        await pressAt(p, frame, '[data-act="vote-yes"]', `motion ${id}: Vote yes`);
        const said = await until("the page's word of what came of the vote", async () => {
            const now = frameOf(p.page, APP);
            const line = now && words(await now.locator("#said").innerText().catch(() => ""));
            return line || undefined;
        });
        check(said === "You voted yes.", `the page says "${said}"`);
        const cost = await costs(p, before, { pushes: 1 }, "Vote yes");
        frame = frameOf(p.page, APP);
        const part = words(await frame.locator(".uv-body").innerText());
        check(part.includes(`You voted yes with ${VOTES} votes. Nothing more is needed from you.`), `"Your part" does not say what ${m.name} voted: "${part.slice(0, 600)}"`);
        const rows = await rowsOf(frame);
        const voted = rows.filter((row) => row.vote);
        check(voted.length === 1 && is(m, voted[0].member) && voted[0].vote === "yes" && voted[0].mine, `the members' rows after the vote: ${JSON.stringify(rows)}`);
        const { motion } = await record(`query { motion(id: "${id}") { ${MOTION} } }`);
        check(Number(motion.yes) === VOTES && same(motion.votes.map((v) => [v.member, v.yes]), [[m.text, true]]), `the record of motion ${id} after the vote: ${JSON.stringify(motion)}`);
        await shot(p, p.page, `voted-${id}`);
        // The way back from a motion is its union's page.
        await pressAt(p, frame, "a.uv-back", `motion ${id}: the way back to ${union.name}`);
        const back = await pageOf(p, "the page the way back leads to", async (f) => !["", `motion ${id}`].includes(await shown(f).catch(() => "")));
        const to = await shown(back);
        check(to.startsWith("union ") && is(union, to.slice(6)), `the way back from motion ${id} leads to "${to}", not to ${union.name}'s page (${union.text})`);
        return `${own}; ${cost}; the page: "${said}", "You voted yes with ${VOTES} votes"; the record: ${motion.yes} of ${motion.total} yes, by ${motion.votes.map((v) => v.member).join(", ")}; the way back is ${union.name}'s page`;
    };
    await step(hashed, `8. ${H.name} votes yes on ${R.name}'s motion, in the union whose name is hashed, and is told what they voted`, () => votes(MH, motions.byReadable, UH));
    await step(readable, `9. ${R.name} votes yes on ${H.name}'s motion, in the union whose name reads back, and is told what they voted`, () => votes(MR, motions.byHashed, UR));

    /** The member withdraws their own motion, on its page. */
    const withdraws = async (m, id) => {
        const { p } = m;
        check(id !== undefined, "there is no motion to withdraw: the step that was to open it did not");
        let frame = await openMotion(m, id);
        check((await frame.locator('[data-act="withdraw"]').count()) === 1, `motion ${id}'s page does not offer ${m.name} "Withdraw this motion"; the rows marked as the reader's: ${JSON.stringify((await rowsOf(frame)).filter((row) => row.mine || row.mark).map((row) => row.member))}; the page: "${words(await frame.locator(".uv-body").innerText()).slice(0, 500)}"`);
        const own = await ownRow(m, frame, `motion ${id}'s page`);
        const before = counted(p);
        await pressAt(p, frame, '[data-act="withdraw"]', `motion ${id}: Withdraw this motion`);
        const said = await until("the page's word of what came of it", async () => {
            const now = frameOf(p.page, APP);
            const line = now && words(await now.locator("#said").innerText().catch(() => ""));
            return line || undefined;
        });
        check(said === "Withdrawn.", `the page says "${said}"`);
        const cost = await costs(p, before, { pushes: 1 }, "Withdraw this motion");
        frame = frameOf(p.page, APP);
        const clock = words(await frame.locator(".uv-clock b").innerText());
        check(clock === "Withdrawn", `the motion's page says "${clock}"`);
        const { motion } = await record(`query { motion(id: "${id}") { ${MOTION} } }`);
        check(motion.state === "withdrawn", `the record of motion ${id}: ${JSON.stringify(motion)}`);
        await shot(p, p.page, `withdrawn-${id}`);
        return `${own}; ${cost}; the page: "${said}"; the record: ${motion.state}`;
    };
    await step(hashed, `10. ${H.name} withdraws their own motion (in ${UR.name})`, () => withdraws(MH, motions.byHashed));
    await step(readable, `11. ${R.name} withdraws their own motion (in ${UH.name})`, () => withdraws(MR, motions.byReadable));
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    const costsOf = [];
    for (const p of [hashed, readable]) {
        if (!p) continue;
        if (p.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
        costsOf.push(await tally(p).catch((e) => `not counted: ${e?.message ?? e}`));
    }
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 12. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const cost of costsOf) console.log(`cost [${ENGINE}] ${cost}`);
    console.log(`union-vote node walk ${ENGINE} ${VIEW.width}x${VIEW.height}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
