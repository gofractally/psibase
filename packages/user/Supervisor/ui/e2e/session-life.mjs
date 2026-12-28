// A SESSION TOKEN'S OWN LIFE DECIDES (gofractally/psibase#2625), WALKED ON A NODE AS A PERSON WOULD: one engine a run
// (ENGINE=chromium|webkit), one person with two accounts, who enters by the network's front page and does everything
// from Home.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with no test flag, its vault unlocked
// by the admin's passkey, every visitor signs in, sign-up open), with THIS TREE'S Supervisor package installed on it.
// Nothing is set up from the command line, and nothing is written into a browser's storage or its clock.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  the person signs up by passkey and is in Home (ONE passkey made, at the vault's page)
//   2  THE ACCOUNT ARRIVED AT HOME'S OWN ADDRESS: the arriving frame (arrive.ts) exchanged the account's sign-in for a
//      session and asked Home's host to set it as its cookie with maxAge = THE LIFE THE TOKEN HAD LEFT, not a fixed
//      30 days. Held exactly: the token says when it runs out (`exp`), the browser says when the frame was answered
//      and when it sent the request, and maxAge is a whole number of seconds between what was left at those two
//      moments. (What the same frame asks of that host afterwards is said in a note: see THE OTHER REQUEST.)
//   3  THE DIRECT READER ANSWERED, the token being live (2 says what it had left): the Roles section of Home's menu
//      is ANSWERED and not failed (the dock asks the registry's plugin for it through the supervisor's host frame
//      under it, and draws the section's word only from an answer), and that frame neither said "the token is read
//      the legacy way" nor loaded any file of the legacy supervisor (the slow way loads it)
//   4  "Sign out": Home is nobody's, and so is its host; nothing signed, the passkey not asked
//   5  "Sign in", "Log in as <account>": ONE passkey prompt, at the vault; Home is the account's again, and the direct
//      reader answers in the new document as in 3
//   6  ONE TRANSACTION, signed in the browser with no prompt ("＋ New account", a name, "Create account"): pushed once
//      and applied, and the chain says whose the account is
//   7  A SECOND ACCOUNT of the same person, from Home's menu ("Log in to another account", "New account"): one more
//      passkey, Home as the second account, and its arrival is held as in 2
//   8  SWITCH IN A WINDOW OF ITS OWN (the second account to the first): the menu's row opens the supervisor's
//      switching page in a window, which asks; "Switch to …" posts the account's session to Home's entering route
//      with `mode=switch` and maxAge = the life the token had left; the window closes; Home, its host and the app in
//      front are the first account's. Nothing signed, no prompt
//   9  SWITCH IN THE SAME WINDOW (the browser gives no window; back to the second account): the tab goes to the
//      switching page, which asks. Where the browser's frames share the supervisor's storage (Chromium) the page
//      itself posts `mode=switch` with the token's life, as in 8. Where a framed origin's storage is kept apart
//      (Playwright's WebKit, as Safari) an account that only ARRIVED at the app is not one the switching page can
//      vouch for: the round is the sign-in page's, with ONE passkey prompt. Either way the tab ends in Home as the
//      second account, and every post to the entering route carried the life of the token in it
//  10  THE SAME ONCE MORE, to the first account, both accounts having been entered by a page at the top by now: no
//      prompt in either browser. Kept apart, the switching page ends at Home's entering page with the VISITOR's
//      session (`visitorOnly`), whose maxAge is that token's life
//  11  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// 3 AND THE LAST PART OF 5 ARE WRITTEN FROM HOME'S SOURCE AS IT STANDS AND HAVE BEEN RUN ON NO CHAIN, with no fault
// planted either: their labels end "(NOT RUN (written by reading))". 7 to 10 take the menu at rest by the same wait
// (`menuOf`), and press what they pressed before.
//
// NOT WALKED, AND WHY: a stored session that HAS RUN OUT (or is within 30 s of it). The node gives every session 30
// days (RTransact::login) and nothing a person or an operator can press shortens one: it could be reached only by
// waiting the 30 days out, by moving the machine's clock, or by writing into the browser's storage. The walk says
// the life the node gave, as it measured it. host/start-reader.ts is not walked either: no page loads it.
//
// NOT HELD AT 3 AND 5, AND WHY: THAT THE READ CARRIED THE ACCOUNT'S TOKEN. At 3 and 5 the account has no shared
// account, and "none" is also what the registry's plugin answers a host with no user (it asks its service nothing
// then). So these two steps hold that the section is answered and not failed, and the reader's own negative holds,
// and not that the read carried the account's token.
//
// THE OTHER REQUEST (a note of the walk, not a failure of it): after arrive.ts's request the same frame starts the
// legacy supervisor to record who the app is entered as, and the Host plugin logs the account in once more and asks
// the host for the same cookie with ITS constant, 30 days (packages/user/Host/plugin/auth/src/lib.rs
// COOKIE_MAX_AGE). That one comes last, so it is the cookie the browser keeps; it outlives its token by the part of
// a second that had passed since the token was made. The sign-in page and the switching page log in by that plugin
// too. The note says the figures of each run.
//
// "THE SAME WINDOW" IS A BROWSER THAT GIVES NO WINDOW (a blocker, an embedded browser): modelled as flows.mjs does,
// by the page's `window.open` answering nothing. Everything else is pressed where it is drawn.
//
// FAULTS IT IS HELD AGAINST (./session-life-faults.mjs: each ONE changed line of the Supervisor page, built and
// INSTALLED ON THE CHAIN in place of the tree's page; the walk is run to its end and judged by the steps that fail):
//   - arrive.ts asks for the cookie for a fixed 30 days again                  -> 2 and 7 fail, and no other step
//   - host/token-reader.ts calls a LIVE token run out (`tokenOf`)              -> 3 and 5 fail, and no other step:
//     the frame itself says "the token is read the legacy way (the token has expired)". Home still comes up as the
//     account, by the legacy supervisor's own check: what a session that had really run out would be answered by.
//     (Of 3 and 5 as they stand this is by reading: the holds that fail them are the ones they had.)
//
//   [ENGINE=webkit] [STOP=<step number>] [GO_ON=1: past a failed step] node session-life.mjs
import { HOST, ROOT, handOff } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { kindOf } from "../../../Tokens/ui/e2e/names.mjs";
import {
    ENGINE, T, accountMenu, check, closeBrowser, costs, counted, counts, frameOf, freeName, fromAccountMenu, homeState, hostOf, note, notes, person, press, reads, red, reds, refusedNames, shot, signUp, since,
    step, tally, toldTo, type, until, words,
} from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore

const THIRTY_DAYS = 30 * 24 * 3600;
/** Where the browser's frames do not see the supervisor's own storage (Safari; Playwright's WebKit keeps it apart too). */
const APART = ENGINE === "webkit";
const HOME_APP = "home";
const WATCHED = ["/common/set-host-cookie", "/common/enter", "/login"];
/** What a session token says of itself: its middle part. */
const claims = (token) => {
    try {
        return JSON.parse(Buffer.from(String(token).split(".")[1], "base64url").toString("utf8"));
    } catch {
        return undefined;
    }
};
const at = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return "";
    }
};

// ------------------------------------------------------------------ what the pages ask of the node, and say
/**
 * Every request of the person's browser that sets or moves a session (`posts`: its body, the frame that made it, the
 * page that frame is under, the browser's own times of it, the node's status, and for `/login` the token answered),
 * every file of the legacy supervisor a frame fetched (`loaded`), and the lines by which a host frame says that one of
 * its own readers had no answer (`said`).
 */
const watch = (p) => {
    p.posts = [];
    p.loaded = [];
    p.said = [];
    const where = (request) => {
        try {
            const frame = request.frame();
            return { frame: at(frame.url()), top: at(frame.page()?.url() ?? "") };
        } catch {
            return { frame: "", top: "" };
        }
    };
    p.context.on("request", (request) => {
        const u = new URL(request.url());
        const app = u.host.split(".")[0];
        if (app === "supervisor" && /^\/assets\/(supervisor|legacy-start)-/.test(u.pathname)) p.loaded.push({ seen: Date.now(), file: u.pathname.split("/").pop(), ...where(request) });
        if (request.method() !== "POST" || !WATCHED.includes(u.pathname)) return;
        const entry = { seen: Date.now(), app, path: u.pathname, body: request.postData() ?? "", ...where(request), request };
        entry.read = new Promise((done) => (entry.done = done));
        p.posts.push(entry);
    });
    const ended = async (request) => {
        const entry = p.posts.find((x) => x.request === request);
        if (!entry) return;
        entry.timing = request.timing();
        const response = await request.response().catch(() => null);
        entry.status = response?.status();
        if (entry.path === "/login") {
            try {
                entry.token = JSON.parse(await response.text()).access_token;
            } catch {
                // (No token was answered, or the answer cannot be read: the request then matches no cookie's value.)
            }
        }
        entry.done();
    };
    p.context.on("requestfinished", (request) => void ended(request));
    p.context.on("requestfailed", (request) => void ended(request));
    const hear = (page) =>
        page.on("console", (m) => {
            if (/the token is read the legacy way|the session is not answered here/.test(m.text())) p.said.push({ seen: Date.now(), under: at(page.url()), text: m.text().slice(0, 200) });
        });
    hear(p.page);
    p.context.on("page", hear);
};
/** The requests among `some` are over (answered or failed), or 5 s have passed. */
const settled = (some) => Promise.race([Promise.all(some.map((x) => x.read)), new Promise((late) => setTimeout(late, 5000))]);
/** The browser's own clock, in milliseconds: when it started `x`, and when the answer to `x` had come. */
const startedAt = (x) => (x.timing?.startTime > 0 ? x.timing.startTime : x.seen);
const answeredAt = (x) => (x.timing?.startTime > 0 ? x.timing.startTime + Math.max(0, x.timing.responseEnd, x.timing.responseStart) : undefined);
/** A request for a host's session cookie, read: what was asked, and what the token in it says. */
const cookieAsked = (x) => {
    let asked;
    try {
        asked = JSON.parse(x.body);
    } catch {
        return undefined;
    }
    return asked?.name === "SESSION" ? { ...x, asked, says: claims(asked.value) } : undefined;
};
/** A post to an app's entering route, read: the form, and what the token in it says. */
const entered = (x) => {
    const form = new URLSearchParams(x.body);
    return { ...x, form, token: form.get("token") ?? "", maxAge: Number(form.get("maxAge")), mode: form.get("mode"), visitorOnly: form.get("visitorOnly") === "1", says: claims(form.get("token") ?? "") };
};
/** The session cookie the browser keeps for Home's host (its value: a token). */
const kept = async (p) => (await p.context.cookies(`https://${HOME_APP}.${ROOT}`)).find((c) => /(^|-)SESSION$/.test(c.name));
/** Who Home's host says is signed in, asked by Home's own page with the browser's cookies. */
const whoami = (page) => page.evaluate(async () => (await (await fetch("/common/whoami", { cache: "no-store" })).json()).account);

/**
 * 2 and 7. THE ARRIVAL, since `from`: the frame supervisor/arrive.html under Home's entering page was answered a
 * token at /login and asked Home's host for its session cookie. THE FIRST such request is arrive.ts's own: its
 * maxAge is the life the token had left, in whole seconds, when the frame worked it out, which was after the answer
 * had come and before the request was sent. Those two moments are the browser's own (the request's timing).
 */
const arrival = async (p, account, from) => {
    const mine = p.posts.filter((x) => x.seen >= from && x.frame === "supervisor/arrive.html" && x.top === `${HOME_APP}/common/enter`);
    await settled(mine);
    const sets = mine.filter((x) => x.app === HOME_APP && x.path === "/common/set-host-cookie").map(cookieAsked).filter(Boolean);
    check(sets.length >= 1, `the arriving frame asked Home's host for no session cookie (it posted: ${mine.map((x) => `${x.app}${x.path}`).join(", ") || "nothing"})`);
    const [first, ...later] = sets;
    const { asked, says } = first;
    check(first.status === 200, `Home's host answered the request ${first.status}`);
    check(typeof says?.exp === "number", "the cookie's value is not a token that says when it runs out");
    check(says.sub === account, `the token in the request is ${says.sub}'s, not ${account}'s`);
    check(asked.httpOnly === true, "the cookie was not asked for as one no page can read");
    const login = mine.find((x) => x.app === "transact" && x.path === "/login" && x.token === asked.value);
    check(login && login.seen <= first.seen, "the token in the request is not one this frame had just been answered at /login");
    const answered = answeredAt(login);
    check(answered !== undefined, "the browser gave no time for the answer of /login: the token's life at that moment cannot be told");
    const most = Math.floor(says.exp - answered / 1000), least = Math.floor(says.exp - startedAt(first) / 1000); // prettier-ignore
    check(Number.isInteger(asked.maxAge), `maxAge is ${JSON.stringify(asked.maxAge)}`);
    check(
        asked.maxAge <= most,
        `the cookie is asked for ${asked.maxAge} s${asked.maxAge === THIRTY_DAYS ? " (a fixed 30 days)" : ""}, MORE than its token has left: the token ran out in ${(says.exp - answered / 1000).toFixed(3)} s when the frame was answered it, ${most} whole seconds`,
    );
    check(asked.maxAge >= least, `the cookie is asked for ${asked.maxAge} s, less than the ${least} whole seconds its token had left when the request was sent`);
    // THE OTHER REQUEST (the top of this file): said, with its figures, and whose token the browser keeps.
    const jar = await kept(p);
    for (const more of later) {
        const left = typeof more.says?.exp === "number" ? more.says.exp - startedAt(more) / 1000 : undefined;
        if (left === undefined || more.asked.maxAge <= left) continue;
        note(
            p.tag,
            `AFTER arrive.ts's REQUEST THE SAME FRAME ASKED Home's HOST FOR THE SAME COOKIE AGAIN, with maxAge ${more.asked.maxAge}${more.asked.maxAge === THIRTY_DAYS ? " (a fixed 30 days)" : ""} for another token of ${more.says.sub}'s, which had ${left.toFixed(3)} s left: ${(more.asked.maxAge - left).toFixed(3)} s more than the token's life. It is the Host plugin's own request (Host/plugin/auth COOKIE_MAX_AGE), made as the legacy supervisor records who the app is entered as${jar?.value === more.asked.value ? ", and it is the cookie the browser keeps" : ""}`,
        );
    }
    return `the arriving frame asked Home's host for SESSION with maxAge ${asked.maxAge}: its token (${says.sub}'s) had ${(says.exp - answered / 1000).toFixed(3)} s left when the frame was answered it and ${(says.exp - startedAt(first) / 1000).toFixed(3)} s when the request was sent; answered ${first.status}${later.length ? `; ${later.length} more request(s) for that cookie followed in the frame (the note)` : ""}`;
};

/**
 * HOME'S ACCOUNT MENU, OPEN AND AT REST: headed by `account`, with its Roles section ANSWERED: the registry's word
 * that the account has no shared account (`#roles-none`), or its rows (`.role-row`); not the empty line of a section
 * that waits (`#roles-waiting`), and not the line of one that failed (`#roles-failed`). Home draws the menu again
 * when the answer comes; a row is pressed when that is over, as a person presses what has stopped moving. `roles`:
 * what the section says.
 */
const menuOf = async (p, account) => {
    const menu = await accountMenu(p);
    const roles = await until(`Home's menu as ${account}, with its Roles section answered`, async () => {
        const drawn = await menu.evaluate((el) => ({ who: el.querySelector("#me-who")?.textContent ?? "", none: el.querySelector("#roles-none")?.textContent ?? "", rows: el.querySelectorAll(".role-row").length, waiting: !!el.querySelector("#roles-waiting"), failed: el.querySelector("#roles-failed")?.textContent ?? "" }));
        const [who, none, failed] = [words(drawn.who), words(drawn.none), words(drawn.failed)];
        if (who.includes(`@${account}`) && !drawn.waiting && !failed && (drawn.rows || none)) return drawn.rows ? `${drawn.rows} account${drawn.rows === 1 ? "" : "s"} listed` : `"${none}"`;
        // (Said when the wait ends unanswered: `until` keeps the last of these.)
        throw new Error(`the menu is headed "${who}"; its Roles section ${failed ? `says "${failed}"` : drawn.waiting ? "is not answered yet" : "has no word"}`);
    });
    return { menu, roles };
};

/**
 * 3 and 5. THE DIRECT READER ANSWERED, since `from`. What the dock asks through the supervisor's host frame under it,
 * and draws only from an answer: the Roles section of Home's menu (`menuOf`). What the slow way leaves behind, and
 * did not: the frame's own line ("the token is read the legacy way (why)", host-entry.ts) and the legacy
 * supervisor's files, which that frame fetches only when it starts the legacy supervisor. (What the section does
 * not say at these steps: the top of this file, NOT HELD AT 3 AND 5.)
 */
const readDirectly = async (p, account, from) => {
    const { page } = p;
    const { roles } = await menuOf(p, account);
    const hosts = page.frames().filter((f) => f.parentFrame() === page.mainFrame() && at(f.url()) === "supervisor/host.html");
    check(hosts.length === 1, `Home has ${hosts.length} host frame(s) of the supervisor's`);
    const slow = p.said.filter((l) => l.seen >= from && /read the legacy way/.test(l.text));
    check(slow.length === 0, `THE DIRECT READER HAD NO ANSWER, and the token was read the slow way: under ${slow[0]?.under} the frame said "${slow[0]?.text}"`);
    const unanswered = p.said.filter((l) => l.seen >= from && /session is not answered here/.test(l.text));
    check(unanswered.length === 0, `the frame's own reader of the session had no answer: under ${unanswered[0]?.under} it said "${unanswered[0]?.text}"`);
    const legacy = p.loaded.filter((a) => a.seen >= from && a.frame === "supervisor/host.html" && a.top.startsWith(`${HOME_APP}/`));
    check(legacy.length === 0, `Home's host frame loaded the legacy supervisor with nothing to sign (${legacy.map((a) => a.file).join(", ")}): the token was not read directly`);
    const others = [...new Set(p.loaded.filter((a) => a.seen >= from).map((a) => `${a.frame} under ${a.top}`))];
    return `Home's menu as ${account}: its Roles section is answered (${roles}); the supervisor's host frame under Home said no "read the legacy way" and fetched no file of the legacy supervisor (fetched since, by other frames only: ${others.join("; ") || "none"})`;
};

/**
 * A POST TO HOME'S ENTERING ROUTE, since `from`, carries THE LIFE OF THE TOKEN IN IT. `pressed`: the walk's clock
 * just before the press that led to it (the page works the life out after that, and before the browser sends the
 * request). The account's session (`mode=switch`) is written in whole seconds left (token-life.ts `lifeOf`); the
 * visitor's (`visitorOnly`) is written from the whole second the clock shows, which is up to one second more.
 */
const lifeCarried = (post, pressed, logins) => {
    check(typeof post.says?.exp === "number", "the token posted to the entering route does not say when it runs out");
    // (The token was answered in this round: then the page had it no earlier than the answer came.)
    const login = logins.find((x) => x.token === post.token);
    const had = Math.max(pressed, (login && answeredAt(login)) ?? 0);
    const most = Math.floor(post.says.exp - had / 1000) + (post.visitorOnly ? 1 : 0), least = Math.floor(post.says.exp - startedAt(post) / 1000); // prettier-ignore
    check(Number.isInteger(post.maxAge), `maxAge is "${post.form.get("maxAge")}"`);
    check(post.maxAge <= most, `the post carries maxAge ${post.maxAge}${post.maxAge === THIRTY_DAYS ? " (a fixed 30 days)" : ""}, more than its token had left (${(post.says.exp - had / 1000).toFixed(3)} s; at most ${most} may be written)`);
    check(post.maxAge >= least, `the post carries maxAge ${post.maxAge}, less than the ${least} whole seconds its token had left when it was sent`);
    return `maxAge ${post.maxAge} for a token with ${(post.says.exp - startedAt(post) / 1000).toFixed(3)} s left as it was sent`;
};
/** The posts to Home's entering route since `from`, each read, and the logins answered since. */
const entersSince = async (p, from) => {
    const mine = p.posts.filter((x) => x.seen >= from);
    await settled(mine);
    return { enters: mine.filter((x) => x.app === HOME_APP && x.path === "/common/enter").map(entered), logins: mine.filter((x) => x.path === "/login" && x.token) };
};

const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
let one;
try {
    const hand = handOff();
    const A = freeName("t1"), B = freeName("t2"), OWNED = freeName("ow"); // prettier-ignore
    console.log(`names: A = ${kindOf(A)}; B = ${kindOf(B)}; OWNED = ${kindOf(OWNED)}`);
    console.log(`the walk: ${ENGINE}; ${A} and then ${B}, one person's, at https://${HOME_APP}.${ROOT}`);
    console.log(
        `the keeper's part (once for the chain, in Chromium): the admin's passkey enrolled and the node's vault unlocked by it, the chain booted from the admin page: ${hand.walk.passed} steps passed, ${hand.walk.failed.length} failed, ${hand.walk.seconds} s; touches of the admin's passkey ${JSON.stringify(hand.walk.touches)}; admin.development ${hand.admin.development}`,
    );
    one = await person("one", { width: 1280, height: 800 });
    watch(one);
    const page = () => one.page;
    /** Home, in `one.page`, as `account`: its own state, its bar, and its host. */
    const inHomeAs = async (account) => {
        await until(`Home as ${account}`, async () => hostOf(page()) === `${HOME_APP}.${ROOT}` && (await homeState(page())).account === account);
        const bar = words(await page().locator("#me").innerText());
        check(bar.includes(account), `Home's bar says "${bar}"`);
        const host = await whoami(page());
        check(host === account, `Home's host says ${JSON.stringify(host)} is signed in, not ${account}`);
        return `Home's own state, its bar ("${bar}") and its host (/common/whoami) all say ${account}`;
    };
    /** The app in front under the dock is told `account` by the network's library, in a document loaded for them. */
    const frontTold = async (account) => {
        // (Home puts the app of its address in front a moment after it knows who is signed in: waited for, up to 15 s.)
        let active;
        for (const end = Date.now() + 15000; !active && Date.now() < end; ) {
            active = (await homeState(page())).active;
            if (!active) await new Promise((next) => setTimeout(next, 100));
        }
        if (!active) return "no app is in front";
        await until(`${active}, in front, told ${account}`, async () => {
            const frame = frameOf(page(), active);
            return frame && (await toldTo(frame)) === account;
        });
        return `${active}, in front, is told ${account}`;
    };
    /** The switching page's question, as drawn in `asking`: who the app is entered as, and who is asked for. */
    const question = async (asking, now, to) => {
        await asking.waitForURL((u) => u.host === `supervisor.${ROOT}` && u.pathname === "/switch.html", { timeout: T });
        await asking.locator("#ask-switch:not([disabled])").waitFor({ state: "visible", timeout: T });
        const title = words(await asking.locator("#ask-title").innerText());
        check(title === `Switch account on ${HOME_APP}.${HOST}?`, `the switching page asks "${title}"`);
        const said = { now: words(await asking.locator("#ask-now").innerText()), to: words(await asking.locator("#ask-to").innerText()), stay: words(await asking.locator("#ask-stay").innerText()), go: words(await asking.locator("#ask-switch").innerText()) };
        check(said.now === now && said.to === to && said.stay === `Stay as ${now}` && said.go === `Switch to ${to}`, `the switching page says ${JSON.stringify(said)}, and Home is ${now}'s and ${to} was pressed`);
        return `"${title}" (${said.now} now; "${said.go}")`;
    };
    /** THE BROWSER GIVES NO WINDOW from here on in this document (the top of this file). */
    const noWindow = () => page().evaluate(() => void (window.open = () => null));
    /** The documents the tab loads from now on, in order. */
    const route = () => {
        const went = [];
        const tab = page();
        // (An address the page writes again without loading anything is said once.)
        const on = (frame) => frame === tab.mainFrame() && went.at(-1) !== at(frame.url()) && went.push(at(frame.url()));
        tab.on("framenavigated", on);
        return { went, end: () => tab.off("framenavigated", on) };
    };

    await step(one, `1. ${A} signs up by passkey from the front page and is in Home`, async () => {
        const before = counted(one);
        const said = await signUp(one, A);
        return `${said}; ${since(one, before).pushes.length} transactions pushed on the way; ${await inHomeAs(A)}`;
    });

    if (stopAt >= 2) await step(one, `2. the account ARRIVED at Home's own address: its host's cookie is asked for with the life its token had left`, () => arrival(one, A, from));

    if (stopAt >= 3) await step(one, "3. the direct reader answered: the Roles section of Home's menu is answered and not failed, and nothing went the slow way (NOT RUN (written by reading))", () => readDirectly(one, A, from));

    let signedOut = Date.now();
    if (stopAt >= 4)
        await step(one, `4. "Sign out": Home is nobody's, and so is its host; nothing signed, no prompt`, async () => {
            const before = counted(one);
            await press(one, page(), page(), (await accountMenu(one)).locator('[data-do="sign-out"]'), "the account menu: Sign out");
            await until("Home as nobody", async () => hostOf(page()) === `${HOME_APP}.${ROOT}` && (await page().evaluate(() => !!window.__home && window.__home.account === null).catch(() => false)));
            await page().locator('#welcome [data-do="sign-in"]').waitFor({ state: "visible", timeout: T });
            const host = await whoami(page());
            check(host === null, `Home's host still says ${JSON.stringify(host)} is signed in`);
            signedOut = Date.now();
            return `${await costs(one, before, { pushes: 0 }, "Sign out")}; Home's page offers "Sign in", and its host says nobody is signed in`;
        });

    if (stopAt >= 5)
        await step(one, `5. "Sign in", "Log in as ${A}": ONE passkey prompt, at the vault; Home is ${A}'s again, and the direct reader answers in the new document (that last part, by the menu's Roles section: NOT RUN (written by reading))`, async () => {
            const before = counted(one);
            await press(one, page(), page(), page().locator('#welcome [data-do="sign-in"]:visible').first(), "Home, signed out: Sign in");
            await page().waitForURL((u) => u.host === `supervisor.${ROOT}` && u.pathname === "/sign-in.html", { timeout: T });
            await press(one, page(), page(), page().locator("#acct-list button.si-btn", { hasText: `Log in as ${A}` }), `the sign-in page: "Log in as ${A}"`);
            const home = await inHomeAs(A);
            const cost = since(one, before);
            check(cost.prompts.length === 1 && cost.prompts[0] === "get@vault", `signing in asked the passkey: ${cost.prompts.join(", ") || "nothing"} (once, at the vault's own origin)`);
            check(cost.pushes.length === 0, `signing in pushed ${cost.pushes.length} transaction(s)`);
            return `0 transactions, 1 passkey prompt (get@vault); ${home}; ${await readDirectly(one, A, signedOut)}`;
        });

    if (stopAt >= 6)
        await step(one, `6. ONE transaction, signed in the browser with no prompt: "＋ New account", the name ${OWNED}, "Create account"; the chain says it is ${A}'s`, async () => {
            const frame = await fromAccountMenu(one, "#me-make-owned", "auth-delg", 'the account menu: "＋ New account"');
            await frame.locator("#new-account #handle").waitFor({ state: "visible", timeout: T });
            await type(one, page(), frame, "#handle", OWNED, "New account: the name");
            await frame.locator("#create:not([disabled])").waitFor({ state: "visible", timeout: T });
            check((await reads("accounts", "exists", { name: OWNED })) === false, `${OWNED} exists before it is made`);
            const before = counted(one);
            await press(one, page(), frame, "#create", "New account: Create account");
            await frame.locator("#created").waitFor({ state: "visible", timeout: T });
            const cost = await costs(one, before, { pushes: 1 }, "Create account");
            const owner = await reads("auth-delg", "getOwner", { owner: OWNED });
            check(owner === A, `auth-delg says the owner of ${OWNED} is ${JSON.stringify(owner)}`);
            await shot(one, page(), "6-transaction");
            return `${cost}; the page: "${words(await frame.locator("#created h1").innerText())}"; the chain: the owner of ${OWNED} is ${owner}`;
        });

    if (stopAt >= 7)
        await step(one, `7. a second account of the same person, ${B}, from Home's menu: one more passkey, Home as ${B}; its arrival is held as in 2`, async () => {
            const began = Date.now();
            const before = counted(one);
            await press(one, page(), page(), (await menuOf(one, A)).menu.locator('[data-do="switch"]'), 'the account menu: "Log in to another account"');
            const tab = page();
            await tab.waitForURL((u) => u.host === `supervisor.${ROOT}` && u.pathname === "/sign-in.html", { timeout: T });
            await press(one, tab, tab, tab.locator('#acct-list button[data-signup="provider"]').first(), "the sign-in page's list of accounts: a new account");
            await tab.waitForURL((u) => u.host === `x-signup.${ROOT}`, { timeout: T });
            await press(one, tab, tab, "#providers button >> nth=0", "the sign-up service's page");
            await tab.waitForURL((u) => u.host === `invite.${ROOT}` && u.pathname.startsWith("/i/"), { timeout: T });
            await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
            await type(one, tab, tab, "form #handle", B, "the invite's page: the name");
            await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), B, { timeout: T });
            one.lastOpened = undefined;
            await press(one, tab, tab, 'form button[type="submit"]', "the invite's page: its button");
            // (The vault's window, to its end: as walk-lib.mjs `signUp` goes through it, one press a screen.)
            let acted = "", decidedAt = 0; // prettier-ignore
            one.page = await until(
                `the sign-up ending in Home as ${B}`,
                async () => {
                    for (const open of one.context.pages()) {
                        if (open.isClosed() || hostOf(open) !== `${HOME_APP}.${ROOT}`) continue;
                        const st = await homeState(open);
                        if (st.account !== B) continue;
                        // (Home as the account, its welcome decided and an app in front or 3 s gone: as `signUp` waits.)
                        if (st.known === "decided" || st.known === null) decidedAt ||= Date.now();
                        if (st.active || (decidedAt && Date.now() - decidedAt > 3000)) return open;
                    }
                    const v = one.lastOpened && !one.lastOpened.isClosed() ? one.lastOpened : undefined;
                    if (!v || hostOf(v) !== `vault.${ROOT}`) return undefined;
                    // (Asked with a limit of its own: a window that leaves for Home under the question would be waited on for half a minute.)
                    const title = words(await v.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
                    if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                        const label = words(await v.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
                        if (`${title}/${label}` !== acted) {
                            acted = `${title}/${label}`;
                            await press(one, v, v, "#act", `the vault's window, "${title}"`);
                        }
                    } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(one, v, v, "#fb-kept", "the vault's window: the passkey is kept");
                    return undefined;
                },
                150000,
            );
            for (const open of one.context.pages()) if (open !== one.page) await open.close().catch(() => {});
            const home = await inHomeAs(B);
            const cost = since(one, before);
            const held = await one.passkeys();
            check(held.length === 2, `the device holds ${held.length} passkeys after the second sign-up`);
            check(cost.prompts.length === 1 && cost.prompts[0] === "create@vault", `the second sign-up asked the passkey: ${cost.prompts.join(", ") || "nothing"} (one is made, at the vault's page)`);
            return `the device holds 2 passkeys; asked of it: ${cost.prompts.join(", ")}; ${cost.pushes.length} transactions pushed on the way; ${home}; ${await arrival(one, B, began)}`;
        });

    if (stopAt >= 8)
        await step(one, `8. SWITCH IN A WINDOW OF ITS OWN, ${B} to ${A}: the switching page asks, posts ${A}'s session to Home's entering route with the life its token had left, and closes; Home is ${A}'s`, async () => {
            const began = Date.now();
            const before = counted(one);
            const row = (await menuOf(one, B)).menu.locator(`[data-switch="${A}"]`);
            await row.waitFor({ state: "visible", timeout: T });
            const tab = page();
            const went = route();
            const opened = one.context.waitForEvent("page", { timeout: 15000 }).catch(() => undefined);
            await press(one, tab, tab, row, `the account menu, "Switch account": ${A}`);
            const win = await opened;
            check(win, `the browser opened no window for the switch: the tab is at ${at(tab.url())}`);
            const asked = await question(win, B, A);
            const address = new URL(win.url());
            check([...address.searchParams.keys()].join(",") === "app,account,path,n,popup" && address.searchParams.get("app") === HOME_APP && address.searchParams.get("account") === A, `the window was opened at ${win.url().slice(0, 200)}`);
            const pressed = Date.now();
            await press(one, win, win, "#ask-switch", `the switching page, in its window: "Switch to ${A}"`);
            const home = await inHomeAs(A);
            await until("the window closing by itself", async () => win.isClosed(), 20000);
            const told = await frontTold(A);
            went.end();
            const { enters, logins } = await entersSince(one, began);
            check(enters.length === 1, `${enters.length} posts went to Home's entering route (${enters.map((x) => `${x.frame} under ${x.top}`).join(", ")})`);
            const [post] = enters;
            check(post.frame === "supervisor/switch.html" && post.mode === "switch" && !post.visitorOnly, `the post to the entering route was made by ${post.frame} with mode ${JSON.stringify(post.mode)}${post.visitorOnly ? ", for the visitor only" : ""}`);
            check(post.says?.sub === A, `the session posted is ${post.says?.sub}'s, not ${A}'s`);
            const life = lifeCarried(post, pressed, logins);
            check(went.went.every((w) => w.startsWith(`${HOME_APP}/`)), `the tab left Home for the switch: ${went.went.join(" > ")}`);
            const cost = await costs(one, before, { pushes: 0 }, "the switch in a window of its own");
            return `${asked}; the post, by the switching page: mode=switch, ${A}'s session, ${life}; the window closed; ${home}; ${told}; the tab loaded ${went.went.length ? went.went.join(" > ") : "nothing"}; ${cost}`;
        });

    /** 9 and 10. The same window: the menu's row with no window given, the question in the tab, "Switch to". What came of it. */
    const inTheTab = async (now, to) => {
        const began = Date.now();
        const before = counted(one);
        const row = (await menuOf(one, now)).menu.locator(`[data-switch="${to}"]`);
        await row.waitFor({ state: "visible", timeout: T });
        await noWindow();
        const went = route();
        await press(one, page(), page(), row, `the account menu, "Switch account": ${to}`);
        const asked = await question(page(), now, to);
        check(!new URL(page().url()).searchParams.has("popup"), `the switching page in the tab was asked for as a window: ${page().url().slice(0, 200)}`);
        const pressed = Date.now();
        await press(one, page(), page(), "#ask-switch", `the switching page, in the tab: "Switch to ${to}"`);
        const home = await inHomeAs(to);
        const told = await frontTold(to);
        went.end();
        check(one.context.pages().filter((open) => !open.isClosed()).length === 1, "a window was opened although the browser gave none");
        const { enters, logins } = await entersSince(one, began);
        check(enters.length >= 1, "nothing was posted to Home's entering route");
        const lives = enters.map((post) => `${post.frame}: ${post.mode ? `mode=${post.mode}, ${post.says?.sub}'s session` : post.visitorOnly ? "the visitor's session" : "a session"}, ${lifeCarried(post, pressed, logins)}`);
        return { asked, home, told, went: went.went, enters, lives, cost: since(one, before) };
    };

    if (stopAt >= 9)
        await step(one, `9. SWITCH IN THE SAME WINDOW (the browser gives none), ${A} to ${B}: the tab goes to the switching page, which asks; it ends in Home as ${B}; every post to the entering route carries its token's life`, async () => {
            const r = await inTheTab(A, B);
            check(r.cost.pushes.length === 0, `the switch pushed ${r.cost.pushes.length} transaction(s)`);
            if (APART) {
                // KEPT APART, and the account only ARRIVED at Home (no page at the top entered Home as it): the
                // switching page cannot vouch for it (switch.ts `proceed`), and the round is the sign-in page's.
                check(r.went.includes("supervisor/sign-in.html"), `the round did not go by the sign-in page: ${r.went.join(" > ")}`);
                check(r.cost.prompts.length === 1 && r.cost.prompts[0] === "get@vault", `the round asked the passkey: ${r.cost.prompts.join(", ") || "nothing"} (once, at the vault)`);
                check(r.enters.every((post) => post.visitorOnly && !post.mode), `a post to the entering route was not the visitor's: ${r.lives.join(" | ")}`);
            } else {
                check(r.cost.prompts.length === 0, `the switch asked the passkey: ${r.cost.prompts.join(", ")}`);
                check(!r.went.includes("supervisor/sign-in.html"), `the round went by the sign-in page: ${r.went.join(" > ")}`);
                check(r.enters.length === 1 && r.enters[0].frame === "supervisor/switch.html" && r.enters[0].mode === "switch" && r.enters[0].says?.sub === B, `the post to the entering route: ${r.lives.join(" | ")}`);
            }
            return `${r.asked}; the tab went ${r.went.join(" > ")}; posted to the entering route: ${r.lives.join(" | ")}; ${r.home}; ${r.told}; 0 transactions, ${r.cost.prompts.length} passkey prompt${r.cost.prompts.length === 1 ? ` (${r.cost.prompts[0]}: kept apart, an account that only arrived is entered by the sign-in page's round)` : "s"}`;
        });

    if (stopAt >= 10)
        await step(one, `10. the same once more, ${B} to ${A}, both entered by a page at the top by now: no prompt; it ends in Home as ${A}; every post to the entering route carries its token's life`, async () => {
            const r = await inTheTab(B, A);
            check(r.cost.pushes.length === 0, `the switch pushed ${r.cost.pushes.length} transaction(s)`);
            check(r.cost.prompts.length === 0, `the switch asked the passkey: ${r.cost.prompts.join(", ")}`);
            check(!r.went.includes("supervisor/sign-in.html"), `the round went by the sign-in page: ${r.went.join(" > ")}`);
            check(r.enters.length === 1 && r.enters[0].frame === "supervisor/switch.html", `the posts to the entering route: ${r.lives.join(" | ")}`);
            // (Kept apart, the switching page ends at the app's entering page with the visitor's session; the account's is the plugin's cookie.)
            if (APART) check(r.enters[0].visitorOnly && !r.enters[0].mode, `kept apart, the post to the entering route: ${r.lives.join(" | ")}`);
            else check(r.enters[0].mode === "switch" && r.enters[0].says?.sub === A, `the post to the entering route: ${r.lives.join(" | ")}`);
            return `${r.asked}; the tab went ${r.went.join(" > ")}; posted to the entering route: ${r.lives.join(" | ")}; ${r.home}; ${r.told}; 0 transactions, 0 passkey prompts`;
        });

    // NOT WALKED (the top of this file): said with what this node gave, as measured at the first arrival.
    const first = one.posts.find((x) => x.path === "/login" && x.token && answeredAt(x) !== undefined);
    const exp = first && claims(first.token)?.exp;
    console.log(
        `not walked [${ENGINE}] a stored session that has run out, or is within 30 s of it: not reachable by a person in a walk. This node's session tokens run out ${typeof exp === "number" ? `${(exp - startedAt(first) / 1000).toFixed(3)} s after they are asked for (30 days is ${THIRTY_DAYS} s)` : "(no token was seen)"}, and nothing a person can press shortens one; host/start-reader.ts is loaded by no page`,
    );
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
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 11. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    console.log(`cost [${ENGINE}] ${cost}`);
    console.log(`session-life walk ${ENGINE}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
