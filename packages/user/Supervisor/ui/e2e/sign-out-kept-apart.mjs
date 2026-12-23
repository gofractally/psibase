// SIGN-OUT AND AN ACCOUNT SWITCH WHERE THE BROWSER KEEPS A FRAMED PAGE'S STORAGE APART (Safari's rule;
// gofractally/psibase#2376, #2810), walked on a node as a person does it: ONE BROWSER, TWO ACCOUNTS, and an app AT
// ITS OWN ADDRESS (the wallet, whose page says who it runs as).
//
// WHY AT ITS OWN ADDRESS. There the supervisor's frame under the app's page is the only thing that says who the app
// runs as, and in such a browser that frame sees nothing the sign-in pages stored: it learns who was entered from
// the vault's frame beside it (supervisor.ts `seedFromVault`), and since gofractally/psibase#2810 it leaves that out
// where its own record, its note and the vault's frame name one account (host/entered-as.ts `nothingLeft`: "the
// short path"). A frame that left it out once too often would go on showing the account that was there before. So
// the walk changes the account three ways and looks each time at what the page says, FROM THE FIRST THING IT DREW.
//
// WHAT IT HOLDS, each on a line of its own with its id ("ok" / "FAIL"); A and B are two accounts of the same browser:
//   1.1  A signs up by passkey and is in Home.
//   1.2  A opens the wallet at its own address: its page says A and has said nobody else. THE BROWSER KEEPS THE
//        FRAME APART: the frame under the wallet's page sees the signed-in cookie and not the sign-in pages' record.
//        (Where it does not, the walk stops there: it would show nothing.)
//   1.3  Loaded again, the page says A and nobody else;
//   1.4  and that load asked `sites` NO TIME for plugin versions (the short path: with the legacy path taken, it is
//        asked once, and the frame loads that path's scripts).
//   2.1  A goes to Home and presses its "Sign out": Home is nobody's.
//   2.2  The wallet's own address, opened then: its page never says A, the tab rests where nobody is signed in, and
//        nothing there offers to go on as A without the passkey.
//   2.3  Opened again: the same, and nobody was taken up (the browser holds no session of the wallet's host as A).
//   2.4  WITH NOBODY SIGNED IN THE WALLET SENDS NOTHING: where its own address still shows a "Send", the form is
//        filled in (a small amount to the chain's producer) and its button pressed if it can be: the chain takes no
//        transaction, and the wallet does not go on as if it had sent. (Whoever the page of 2.2 names.)
//   2.5  HOME, OPENED IN A NEW TAB THEN, STAYS HOME: the supervisor's page it asks (is this browser signed in?) says
//        no, for the dock was left, and the tab is not sent to the sign-in page by itself.
//   3.1  B signs up in the same browser, from Home.
//   3.2  B opens the wallet at its own address: its page says B, and AT NO MOMENT A.
//   3.3  Loaded again: B and nobody else;  3.4  `sites` asked no time.
//   4.1  THE WALLET IS SWITCHED, where a person switches an app at its own address: its own account menu, "Switch
//        account" ("Another account", where the menu lists accounts itself), and the other account's row among the
//        sign-in page's accounts ("Continue as", or "Log in as" with the passkey). The page says that account, and
//        never the one before once the row is pressed.  4.2  Loaded again: the same;  4.3  `sites` asked no time.
//   4.4  AND BACK the same way;  4.5  loaded again: the same;  4.6  `sites` asked no time.
//        BOTH WAYS ARE WALKED WHATEVER 3 SHOWED: 4.1 goes to the account the wallet's page does not name then (to A
//        where 3 holds; to B where the wallet still says A), 4.4 back.
//   THE SECOND ROUND (gofractally/psibase#3190), by B, in the window its passkey was made in. Under Home the
//   supervisor's frame keeps a record of its own of who is entered, and after ONE sign-out that record says "left"
//   for good: nothing a sign-in page does reaches it. A frame that took its own record for the sign-in pages' would,
//   at the next "Sign out", find nobody to sign out: the vault is told of no account, and the next "Sign in" goes on
//   as the account with no passkey.
//   6.1  B goes to Home and presses its "Sign out": Home is nobody's.
//   6.2  THE KEY THE VAULT'S OWN PAGES KEPT FOR B is still on the device then (counted in a file of the vault's
//        address that runs no script: no page of the vault has opened since), and IS DELETED AS SOON AS A PAGE OF THE
//        VAULT OPENS, whichever page.
//   6.3  B comes back by the passkey: Home's "Sign in", "Log in as B", the vault's page. Home as B; the passkey was
//        asked for.
//   6.4  B presses Home's "Sign out" again: Home is nobody's.
//   6.5  HOME'S "SIGN IN", PRESSED THEN BY WHOEVER HOLDS THE DEVICE: the tab rests at the sign-in page, which offers B
//        only with its passkey ("Log in as"); Home was not entered, and the vault's own page asked nothing.
//   6.6  B goes in again: THE PASSKEY IS ASKED FOR before Home is B's.
//   5    every press was made where the thing is drawn, in the window, with nothing over it; no request left for a
//        name that is not the chain's.
// Each line says what it cost: the presses, what was asked of the passkey, the transactions pushed, and what the
// vault's own page showed or asked on the way. A line that fails says what stands under the wallet's page: who its
// host takes the browser for, the names of the cookies the browser holds for it and for the sign-in pages' host, and
// which of the frame's own stored records name an account (names of cookies and records, never what they hold).
// The last line: how many held, how many failed, how many are open on head (the list below, OPEN_ON_HEAD).
//
// ACCOUNTS ARE COMPARED BY NUMBER (Tokens ui/e2e/names.mjs): a name that is stored hashed is written two ways, its
// spelling and the text of its number, and a page may show either. A is readable. B is readable, or with
// HASHED_USER=1 one that is stored hashed (walk-lib's second person): run it both ways.
//
// WHAT THE PAGE SAYS is read two ways. At rest: the text of the wallet's page as a person reads it. And from its
// first drawn state: every document of the wallet at the top of a tab tells the walk, at each change of what it
// shows and before it is drawn, when the name of either account (in either spelling) first stands in it. A page that
// showed the wrong account for one frame and then put itself right is a FAIL.
//
// HOME'S "LOG IN TO ANOTHER ACCOUNT" IS NOT THE SWITCH WALKED IN 4. It changes who Home is; an app at its own
// address has a session of its own and keeps it (sign-out-every-app.mjs says so at its head), and under Home's
// dock the frame always takes the legacy path. What changes the wallet at its own address is the wallet's own menu,
// and the walk stays in the tab: a row of the menu's own list of accounts opens the supervisor's switching page in
// a window (host-only-menu.mjs and flows.mjs walk that), and THE PASSKEY OF CHROMIUM'S DEVICE answers only in the
// window it was made in.
//
// TWO WINDOWS, FOR THAT REASON ONLY. A's passkey is made in the window A signs up in and B's in the window B's
// sign-up opens, and a passkey copied to another window no longer gives its secret. So what A does is done in A's
// window and what B does in B's, as sign-out-every-app.mjs has it; the other window is left on Home meanwhile (a
// tab of the wallet left open follows a switch by loading again, which is not this walk's). A person's device has
// no such limit.
//
// THE BROWSER is Chromium made to keep a framed origin's storage apart under each top-level origin by
// packages/user/Vault/e2e/partitioned.mjs, loaded before this file, with the three switches the wallet's walk is run
// with in that mode. VAULT_APPROVE=1: where the vault's own page stops and asks whether an app may use an account,
// THE LOADER presses its one control; this walk does not press there, counts each such page and says its words.
// Playwright's WebKit does not keep these frames apart on a network whose hosts are one site, and real Safari is
// not driven here: neither is shown by this.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: no test flag, every visitor signs in,
// sign-up open), with this tree's Supervisor package installed on it. Two accounts are made on it.
//
// FAULT IT IS HELD AGAINST (planted in host/entered-as.ts `nothingLeft`, built and installed in place of the tree's
// page): the short path taken whenever the frame's own record names an account, its note and the vault's frame not
// compared. 4.1 fails: after the other account's row is pressed the wallet's page still says the account before,
// while its host takes the browser for the new one; 4.2 fails the same way, loaded again. With the short path never
// taken (head before gofractally/psibase#2810), 1.4, 4.3 and 4.6 fail: `sites` is asked once in each load.
// AND (planted in host/sign-out.ts `signOutOf`): the account noted for the sign-in pages only where the frame finds
// no record under their record's name (head before gofractally/psibase#2831's first half). 3.2 fails: the wallet B
// opens says A.
// AND (planted in signed-mark.ts `signedButApart`): a frame taken to see the sign-in pages' record wherever a record
// of that name is in its storage (head before gofractally/psibase#3190). 6.5 fails: Home's "Sign in" leads straight
// into Home as B, the vault's page having asked once whether Home may use B; 6.6 fails: nobody was asked for the
// passkey. AND (planted in Vault ui/src/page.ts `start`): `ownPageStarts` not called. 6.2 fails, and nothing else:
// the key stays. AND (planted in Vault ui/src/frame.ts): the account's epoch not raised when the dock is left. 2.4
// fails: the wallet sends, the chain takes the transaction and the page goes on to the token's; 6.2 fails too (no
// key is behind its account then). AND (planted in sign-in/probe-answer.ts `answerFor`): the kept-apart rule asked
// before "the asker was left". 2.5 fails: Home is told that the browser is signed in, and the new tab goes to the
// sign-in page and rests there.
//
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 [HASHED_USER=1]
//       node --import <a folder that holds partitioned.mjs beside playwright-core>/partitioned.mjs sign-out-kept-apart.mjs
import { ROOT, handOff, originOf } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { atRest } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { ENGINE, HOME, T, accountMenu, check, closeBrowser, counts, freeName, homeState, hostOf, notes, outcomeOf, person, press, red, reds, signUp, step, tally, type, until, words } from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore
import { kindOf, numberText } from "../../../Tokens/ui/e2e/names.mjs";

const SWITCHES = ["VAULT_PARTITIONED", "FRAMES_PARTITIONED", "VAULT_APPROVE"];
if (ENGINE !== "chromium" || SWITCHES.some((name) => process.env[name] !== "1")) {
    console.error(`usage: ${SWITCHES.map((name) => `${name}=1`).join(" ")} [HASHED_USER=1] node --import <a folder that holds partitioned.mjs beside playwright-core>/partitioned.mjs sign-out-kept-apart.mjs\n(Chromium only: the loader is packages/user/Vault/e2e/partitioned.mjs, and the chain is the keeper's)`);
    process.exit(2);
}

// OPEN ON HEAD (issue 2831). The lines named here, by their ids, FAIL on head: after Home's "Sign out" in a browser
// that keeps the frames apart, the wallet at its own address goes on as the account that left UNTIL A SIGN-IN PAGE
// IS OPENED in that browser (2.2, 2.3: nobody has opened one yet). They are walked and held as every other line.
// One that fails is printed in full with "OPEN (issue 2831)" where "FAIL" would stand, and is counted apart. ONE
// THAT HOLDS IS A FAILURE ("no longer open"): the day the hole is mended this list is emptied, or the walk is red.
// Nothing else is softened: the walk passes only if every other line held AND every line named here failed.
// (3.2 to 3.4 were on this list: the next person got the wallet of the one who left. They hold since the frame that
// does Home's sign-out notes the account for the sign-in pages whatever record it finds, host/sign-out.ts: B passes
// a sign-in page to sign up, and that page ends A's session at the wallet's host.)
const OPEN_ISSUE = "2831";
const OPEN_ON_HEAD = ["2.2", "2.3"];

const WALLET = "tokens";
const AT = { wallet: `${WALLET}.${ROOT}`, home: `home.${ROOT}`, signIn: `supervisor.${ROOT}`, vault: `vault.${ROOT}` };
/** One of the two accounts: its name, and the ways it is written (its spelling; the text of its number, where that is another). */
const account = (name) => ({ name, spellings: [...new Set([name, numberText(name)])] });
const A = account(freeName("w1"));
const B = account(freeName("w2"));
const cast = [A, B];
/** Whether `text` names `who`, BY THE ACCOUNT'S NUMBER. */
const names = (text, who) => {
    try {
        return typeof text === "string" && text !== "" && numberText(text) === numberText(who.name);
    } catch {
        return false;
    }
};
const said = [];
/** The ids of the lines on the list at the top that failed, as the list says they do. */
const openFailed = [];
/** Runs in every document: the wallet's own page, at the top of its tab, tells the walk when a name first stands in what it shows. */
const tellsWhoItNames = ([app, spellings]) => {
    if (window.top !== window || !location.hostname.startsWith(`${app}.`)) return;
    const told = new Set();
    const look = () => {
        const text = document.querySelector("main")?.textContent ?? "";
        for (const spelling of spellings) {
            if (told.has(spelling) || !text.includes(spelling)) continue;
            told.add(spelling);
            window.__walkSaid?.(spelling);
        }
    };
    new MutationObserver(look).observe(document, { subtree: true, childList: true, characterData: true });
};
/** Who the wallet's own host takes the browser for, asked by the wallet's page with the browser's cookies. */
const askedOfItsHost = async () => (await (await fetch("/common/whoami", { cache: "no-store" })).json()).account;
/** What the supervisor's frame sees from where it is: the signed-in cookie, the sign-in pages' record, its own note for the app. */
const seenByTheFrame = ({ app, written }) => {
    const kept = (key) => {
        try {
            return window.localStorage.getItem(key);
        } catch {
            return null;
        }
    };
    // (The legacy path's own scripts, as this document loaded them: the list is the document's, new with each load.)
    const legacy = performance.getEntriesByType("resource").filter((entry) => /\/assets\/(legacy-start|supervisor)-/.test(entry.name)).length;
    // (Which of this frame's own stored records name each of the two accounts: the records' names, never what they hold.)
    const naming = written.map((spellings) => {
        const keys = [];
        try {
            for (let i = 0; i < window.localStorage.length; i += 1) {
                const key = window.localStorage.key(i);
                const value = window.localStorage.getItem(key) ?? "";
                if (spellings.some((spelling) => value.includes(spelling))) keys.push(key);
            }
        } catch {
            // No storage here.
        }
        return keys.sort();
    });
    return { signed: document.cookie.split(/;\s*/).includes("__Host-SIGNED=1"), record: kept("psibase.accounts.v1") !== null, note: kept(`psibase.taken-up.v1.${app}`), legacy, naming };
};

const started = Date.now();
let p;
try {
    console.log(`the walk: chromium 1280x800, framed storage kept apart by the loader (${SWITCHES.map((name) => `${name}=1`).join(" ")}); A: ${kindOf(A.name)}; B: ${kindOf(B.name)}; the wallet's own address is ${originOf(WALLET)}`);
    p = await person("both", { width: 1280, height: 800 });
    await p.context.exposeBinding("__walkSaid", (source, spelling) => {
        const who = cast.find((one) => one.spellings.includes(spelling));
        if (who && source.frame === source.page.mainFrame()) said.push({ who, spelling });
    });
    await p.context.addInitScript(tellsWhoItNames, [WALLET, cast.flatMap((one) => one.spellings)]);
    /** The vault's own page on the way into an app, each time a tab came to it (the loader presses there). */
    let approvals = 0;
    const counted = (page) =>
        page.on("framenavigated", (frame) => {
            if (frame !== page.mainFrame()) return;
            try {
                const to = new URL(frame.url());
                if (to.host === AT.vault && to.pathname === "/grant.html") approvals += 1;
            } catch {
                // Not an address.
            }
        });
    p.context.pages().forEach(counted);
    p.context.on("page", counted);

    /**
     * A line of the walk, by its id, with what it cost said after it. A LINE THE LIST AT THE TOP NAMES is walked and
     * held as any other: failing, it is printed in full with "OPEN (issue N)" where "FAIL" would stand, and counted
     * apart; holding, it is a failure of the walk, which says to take it off the list.
     */
    const walked = async (id, label, fn, options) => {
        const from = { presses: p.presses, asked: p.asked.length, pushes: p.pushes.length, approvals };
        const cost = () =>
            `${p.presses - from.presses} presses; the passkey asked ${p.asked.slice(from.asked).map((a) => `${a.op}@${a.at}`).join(", ") || "nothing"}; ${p.pushes.length - from.pushes} transactions; the vault's own page on the way into an app ${approvals - from.approvals} time(s)`;
        const line = async () => {
            try {
                return `${await fn()} [${cost()}]`;
            } catch (e) {
                if (e instanceof Error) e.message = `${e.message} [${cost()}]`;
                throw e;
            }
        };
        if (!OPEN_ON_HEAD.includes(id)) return step(p, `${id} ${label}`, line, options);
        let failed = false;
        const print = console.log;
        console.log = (first, ...rest) => print(failed && typeof first === "string" && first.startsWith("FAIL ") ? `OPEN (issue ${OPEN_ISSUE}) ${first.slice(5)}` : first, ...rest);
        try {
            return await step(
                p,
                `${id} ${label}`,
                async () => {
                    let said;
                    try {
                        said = await line();
                    } catch (e) {
                        failed = true;
                        throw e;
                    }
                    throw new Error(`NO LONGER OPEN: this line holds. Take ${id} off OPEN_ON_HEAD (issue ${OPEN_ISSUE}) at the top of this walk. What it said: ${said}`);
                },
                { fatal: false },
            );
        } finally {
            console.log = print;
            if (failed) openFailed.push(id);
        }
    };

    // ------------------------------------------------------------------ the wallet's own page
    /** Those of the two accounts the wallet's page names now, in what a person reads there. */
    const namedOn = async (page) => {
        const text = words(await page.locator("main").innerText({ timeout: 2000 }).catch(() => ""));
        return cast.filter((who) => who.spellings.some((spelling) => text.includes(spelling)));
    };
    /** The wallet's page says nobody is signed in to it. */
    const nobodyOn = (page) => page.locator('main [data-testid="sign-in-how"]').isVisible().catch(() => false);
    const theFrameUnder = async (page) => {
        const frame = page.frames().find((one) => one.url().startsWith(`https://${AT.signIn}/host.html`));
        return frame ? frame.evaluate(seenByTheFrame, { app: WALLET, written: cast.map((who) => who.spellings) }).catch(() => undefined) : undefined;
    };
    const wordsOfTheFrame = (seen) => {
        if (!seen) return "the supervisor's frame under it could not be asked";
        let noted;
        try {
            noted = JSON.parse(seen.note ?? "null")?.account;
        } catch {
            noted = undefined;
        }
        const whose = cast.find((who) => names(noted, who));
        const stored = cast.map((who, i) => `${who.name} in ${seen.naming[i].length ? seen.naming[i].slice(0, 8).join(", ") : "none"}`).join("; ");
        return `the frame under it sees the signed-in cookie: ${seen.signed ? "yes" : "no"}, the sign-in pages' record: ${seen.record ? "yes" : "no"}; its note of what it took up last names ${whose ? whose.name : seen.note === null ? "nobody (none)" : "another account"}; its own stored records that name an account: ${stored}`;
    };
    /** Nothing but `who` was said by the wallet's pages since `from`. */
    const saidOnly = (from, who, what) => {
        const others = [...new Set(said.slice(from).filter((one) => one.who !== who).map((one) => one.who.name))];
        check(others.length === 0, `${what}: THE WALLET'S PAGE SHOWED ${others.join(" and ")} (${said.slice(from).map((one) => one.who.name).join(", then ")})`);
    };
    /** What stands under the wallet's page now, in words: who its host takes the browser for, and what the frame under it sees. */
    const cookiesFor = async (app) => (await p.context.cookies(`${originOf(app)}/`)).map((cookie) => cookie.name).sort().join(", ") || "none";
    const under = async (page) =>
        `its host takes the browser for ${(await page.evaluate(askedOfItsHost).catch(() => undefined)) ?? "nobody"}; the browser's cookies (their names) for the wallet's host: ${await cookiesFor(WALLET)}; for the sign-in pages' host: ${await cookiesFor("supervisor")}; ${wordsOfTheFrame(await theFrameUnder(page))}`;
    /** The wallet's page says `who` now, and has said nobody else since `from`. What stands there, in words. */
    const standsAs = async (page, who, from, what) => {
        const now = await namedOn(page);
        const stands = hostOf(page) === AT.wallet ? await under(page) : `the tab is at ${hostOf(page)}`;
        check(now.length === 1 && now[0] === who, `${what}: the wallet's page says ${now.map((one) => one.name).join(" and ") || ((await nobodyOn(page)) ? "that nobody is signed in" : "no account")}, not ${who.name}; ${stands}`);
        try {
            saidOnly(from, who, what);
        } catch (e) {
            if (e instanceof Error) e.message = `${e.message}; ${stands}`;
            throw e;
        }
        return `the wallet's page says ${who.name} and has said nobody else; ${stands}`;
    };
    /** The row of `who` among the sign-in page's accounts, by one of `ways` ("Continue as", "Log in as"): the account read BY NUMBER. */
    const rowOf = async (page, who, ways) => {
        const rows = page.locator("#acct-list button >> visible=true");
        const texts = (await rows.allInnerTexts().catch(() => [])).map(words);
        const at = texts.findIndex((text) => ways.some((way) => text.startsWith(`${way} `) && names(text.slice(way.length + 1), who)));
        return at < 0 ? undefined : { row: rows.nth(at), text: texts[at] };
    };
    /**
     * ON THE WAY INTO THE WALLET as `who`, from the press or the address that began it until the wallet's own page
     * names an account or says nobody is signed in. What a screen on the way asks is answered as a person would, each
     * screen once: the sign-in page's "Continue as" for this account (`rowPressed`: the way began with a press on the
     * account's row, and no row is pressed again), and the one control of the vault's passkey page. The vault's page
     * that asks whether the app may use the account is the loader's to press. What was met, in words.
     */
    /**
     * A PAGE OF THE VAULT MET ON THE WAY (`at`: where the tab is): its one control pressed, each screen once; the page
     * that asks whether an app may use the account is the loader's to press, and only said. `seen`: what was met so
     * far (`met`, in words) and the screen last pressed (`acted`).
     */
    const theVaultsPage = async (page, at, seen) => {
        const title = words(await page.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
        if (at.pathname === "/grant.html") {
            if (title && !seen.met.includes(`the vault's page: "${title}"`)) seen.met.push(`the vault's page: "${title}"`);
        } else if (title && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
            const label = words(await page.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
            if (`${at.pathname}/${title}/${label}` !== seen.acted) {
                seen.acted = `${at.pathname}/${title}/${label}`;
                seen.met.push(`the vault's page "${title}": "${label}" pressed`);
                await press(p, page, page, "#act", `the vault's page, "${title}"`);
            }
        }
    };
    const toTheWallet = async (page, who, what, rowPressed = false) => {
        const seen = { met: [], acted: "" };
        const { met } = seen;
        let answered = rowPressed;
        await until(
            what,
            async () => {
                const at = new URL(page.url());
                if (at.host === AT.wallet) return (await namedOn(page)).length > 0 || (await nobodyOn(page));
                if (at.host === AT.vault) await theVaultsPage(page, at, seen);
                else if (at.host === AT.signIn && !answered) {
                    const asked = await rowOf(page, who, ["Continue as"]);
                    if (asked) {
                        answered = true;
                        met.push(`the sign-in page asked: "${asked.text}" pressed`);
                        await press(p, page, page, asked.row, `the sign-in page's question on the way into the wallet`);
                    }
                }
                return false;
            },
            120000,
        );
        return met.join("; ") || "nothing was asked on the way";
    };
    /** The wallet's own address, opened in `page` as a bookmark opens it, on to its page. Where the look at what it says begins, and what was met. */
    const byItsAddress = async (page, who, what) => {
        const from = said.length;
        await page.goto(`${originOf(WALLET)}/`).catch(() => {});
        return { from, met: await toTheWallet(page, who, what) };
    };
    /** The wallet's page loaded again in `page`: what its page and frames asked meanwhile, and where the look at what it says begins. */
    const loadedAgain = async (page) => {
        const seen = { from: said.length, versions: 0, files: 0, requests: 0, legacy: undefined };
        const heard = (request) => {
            const url = request.url();
            seen.requests += 1;
            if (request.method() === "POST" && url.includes("//sites.") && url.includes("/plugin-hashes")) seen.versions += 1;
            if (request.method() === "GET" && /\/plugin\.wasm(\?|$)/.test(url)) seen.files += 1;
        };
        page.on("request", heard);
        try {
            await page.reload();
            // (To where the frame under the page has answered it: the page is "Live" as an account only once the frame
            // has read who is entered, which it does after it took up what was left, or left that out. Not the
            // browser's "network idle": the frame keeps a worker that is never reported as finished.)
            await until(
                "the wallet's page, loaded again, says who it is and is live, or says that nobody is signed in",
                async () => hostOf(page) === AT.wallet && ((await nobodyOn(page)) || ((await namedOn(page)).length > 0 && (await page.locator('[role="status"]', { hasText: /^Live$/ }).first().isVisible()))),
            );
            seen.legacy = (await theFrameUnder(page))?.legacy;
        } finally {
            page.off("request", heard);
        }
        return seen;
    };
    /** The two lines of a load again: who the page says, and what that load asked of `sites`. */
    const again = async ([says, asked], page, who) => {
        let seen;
        await walked(
            says,
            `loaded again, the wallet's page says ${who.name} and nobody else, from the first thing it drew`,
            async () => {
                seen = await loadedAgain(page);
                return standsAs(page, who, seen.from, "loaded again");
            },
            { fatal: false },
        );
        await walked(
            asked,
            `that load asked sites no time for plugin versions: nothing was left to take up, and the legacy path was left out`,
            async () => {
                check(seen, "the wallet's page was not loaded again");
                const counted = `${seen.requests} requests in that load, ${seen.files} of them for a legacy plugin file; the frame loaded ${seen.legacy ?? "an unknown number of"} script(s) of the legacy path`;
                check(seen.versions === 0, `sites was asked ${seen.versions} time(s) for plugin versions (${counted})`);
                return `0 questions to sites; ${counted}`;
            },
            { fatal: false },
        );
    };
    /** `page` left on Home: the window a person is not using. */
    const leftOnHome = async (page) => {
        await page.goto(`${HOME}/`).catch(() => {});
        await until("Home in the window that is left", async () => hostOf(page) === AT.home && (await page.evaluate(() => !!window.__home).catch(() => false)));
    };
    const MENU = 'button[aria-label="Account menu"]';
    const row = (page, label) => page.locator('[role="menuitem"]', { hasText: new RegExp(`^\\s*${label}\\s*$`) }).first();
    /**
     * THE WALLET SWITCHED from `was` to `to` in `page`, at its own address: its account menu, "Switch account" (and
     * "Another account", where the menu lists accounts itself), `to`'s row among the sign-in page's accounts, and on
     * to the wallet's page. What stands there, in words.
     */
    const switched = async (page, was, to) => {
        const before = await byItsAddress(page, was, `the wallet's own page in this window, before the switch`);
        const first = await namedOn(page);
        check(first.length === 1 && first[0] === was, `before the switch the wallet's page says ${first.map((one) => one.name).join(" and ") || "no account"}, not ${was.name}: there is no switch from ${was.name} to walk; ${hostOf(page) === AT.wallet ? await under(page) : `the tab is at ${hostOf(page)}`}`);
        saidOnly(before.from, was, "before the switch");
        await press(p, page, page, MENU, "the wallet's bar: the account's button");
        await press(p, page, page, row(page, "Switch account"), 'the wallet\'s menu: "Switch account"');
        const where = await until("the accounts on the sign-in page, or the menu's own list of them", async () => (hostOf(page) === AT.signIn ? "the sign-in page" : (await row(page, "Another account").isVisible().catch(() => false)) ? "the menu's own list" : undefined));
        if (where === "the menu's own list") await press(p, page, page, row(page, "Another account"), 'the wallet\'s menu: "Another account"');
        const offered = await until(`the row of ${to.name} among the sign-in page's accounts`, async () => (hostOf(page) === AT.signIn ? rowOf(page, to, ["Continue as", "Log in as"]) : undefined));
        const from = said.length;
        await press(p, page, page, offered.row, `the sign-in page's accounts: "${offered.text}"`);
        const met = await toTheWallet(page, to, `the wallet's own page after "${offered.text}"`, true);
        return `"Switch account" led to ${where}; pressed "${offered.text}"; on the way: ${met}; ${await standsAs(page, to, from, `after "${offered.text}"`)}`;
    };

    // ====================================================================== 1
    await walked("1.1", `${A.name} signs up by passkey from the network's front page: in Home`, () => signUp(p, A.name));
    const windowOfA = p.page;
    await walked("1.2", `${A.name} opens the wallet at its own address: its page says ${A.name} and nobody else; the browser keeps the frame under it apart from the sign-in pages`, async () => {
        const { from, met } = await byItsAddress(windowOfA, A, `the wallet's own page, opened by ${A.name}`);
        const stands = await standsAs(windowOfA, A, from, "opened at its own address");
        const seen = await theFrameUnder(windowOfA);
        check(seen, "no frame of the supervisor's host page is under the wallet's page");
        check(seen.signed && !seen.record, `THIS BROWSER DOES NOT KEEP THE FRAME UNDER THE WALLET'S PAGE APART (the signed-in cookie seen: ${seen.signed}; the sign-in pages' record seen: ${seen.record}): the walk would show nothing. Is the loader loaded before it?`);
        return `on the way: ${met}; ${stands}`;
    });
    await again(["1.3", "1.4"], windowOfA, A);

    // ====================================================================== 2
    /** `who` goes to Home in `tab` and presses its "Sign out": Home is nobody's. What the browser holds then, by name. */
    const signedOutAtHome = async (tab, who) => {
        p.page = tab;
        await tab.goto(`${HOME}/`).catch(() => {});
        await until(`Home as ${who.name}`, async () => hostOf(tab) === AT.home && names((await homeState(tab)).account, who));
        await press(p, tab, tab, (await accountMenu(p)).locator('[data-do="sign-out"]'), 'Home\'s account menu: "Sign out"');
        // (Where Home's own frame could not do it the tab goes to the sign-in page, which asks: answered, once, and said.)
        let asks = 0;
        await until(`Home as nobody after "Sign out"`, async () => {
            if (hostOf(tab) === AT.home) return tab.evaluate(() => !!window.__home && window.__home.account === null).catch(() => false);
            if (!asks && hostOf(tab) === AT.signIn && (await tab.locator("#leave-go").isVisible().catch(() => false))) {
                asks += 1;
                await press(p, tab, tab, "#leave-go", 'the sign-in page\'s question: "Log out"');
            }
            return false;
        });
        return `Home is nobody's; the sign-in page asked ${asks} time(s) on the way; the browser's cookies (their names) then, for Home's host: ${await cookiesFor("home")}; for the wallet's host: ${await cookiesFor(WALLET)}; for the sign-in pages' host: ${await cookiesFor("supervisor")}`;
    };
    await walked("2.1", `${A.name} goes to Home and presses its "Sign out": Home is nobody's`, () => signedOutAtHome(windowOfA, A));
    /** The wallet's own address opened with nobody signed in, to where the tab rests: what stands there. */
    const openedByNobody = async (what) => {
        const from = said.length;
        await windowOfA.goto(`${originOf(WALLET)}/`).catch(() => {});
        const rest = await until(
            `${what}: the tab at rest`,
            async () => {
                if (hostOf(windowOfA) === AT.wallet) {
                    const now = await namedOn(windowOfA);
                    if (now.length) return { somebody: true, words: `the wallet's page, which says ${now.map((one) => one.name).join(" and ")}` };
                    return (await nobodyOn(windowOfA)) ? { words: "the wallet's page, which says nobody is signed in" } : undefined;
                }
                if (hostOf(windowOfA) !== AT.signIn) return undefined;
                const offers = (await windowOfA.locator("#signin .si-btn >> visible=true").allInnerTexts().catch(() => [])).map(words).filter(Boolean);
                return offers.length ? { words: `the sign-in page, which offers ${offers.map((one) => `"${one}"`).join(", ")}` } : undefined;
            },
            90000,
        );
        const stands = hostOf(windowOfA) === AT.wallet ? `; ${await under(windowOfA)}` : "";
        check(!rest.somebody, `${what}: the tab rests at ${rest.words}${stands}`);
        try {
            saidOnly(from, undefined, what);
        } catch (e) {
            if (e instanceof Error) e.message = `${e.message}; the tab rests at ${rest.words}${stands}`;
            throw e;
        }
        const goesOn = await rowOf(windowOfA, A, ["Continue as"]);
        check(!goesOn, `${what}: the sign-in page offers "${goesOn?.text}", with no passkey`);
        const session = (await p.context.cookies(`${originOf(WALLET)}/`)).find((cookie) => /(^|-)SESSION$/.test(cookie.name) && cookie.value);
        let whose;
        try {
            whose = session ? JSON.parse(Buffer.from(session.value.split(".")[1], "base64url").toString("utf8")).sub : undefined;
        } catch {
            whose = "(not a token that says whose it is)";
        }
        return { rest: rest.words, whose };
    };
    await walked(
        "2.2",
        `the wallet's own address, opened then: its page never says ${A.name}, the tab rests where nobody is signed in, and nothing there offers to go on as ${A.name} without the passkey`,
        async () => {
            const { rest, whose } = await openedByNobody("opened after the sign-out");
            return `the tab rests at ${rest}; the browser holds ${whose === undefined ? "no session of the wallet's host" : `a session of the wallet's host that names ${whose}`}`;
        },
        { fatal: false },
    );
    await walked(
        "2.3",
        `opened again: the same, and nobody was taken up: the browser holds no session of the wallet's host as ${A.name}`,
        async () => {
            const { rest, whose } = await openedByNobody("opened again after the sign-out");
            check(!names(whose, A), `the browser holds a session of the wallet's host that names ${whose}, after ${A.name} signed out and the wallet's address was opened twice`);
            return `the tab rests at ${rest}; the browser holds ${whose === undefined ? "no session of the wallet's host" : `a session of the wallet's host that names ${whose}`}`;
        },
        { fatal: false },
    );
    await walked(
        "2.4",
        `with nobody signed in the wallet at its own address sends nothing: no "Send" can be pressed there, or the chain takes no transaction and the wallet does not go on as if it had sent`,
        async () => {
            const tab = windowOfA;
            const to = handOff().chain.producer;
            const from = p.pushes.length;
            /** The transactions the browser pushed since the line began, and those of them the chain took. */
            const pushed = async () => {
                const made = p.pushes.slice(from);
                await Promise.all(made.map((one) => one.read));
                return { made: made.length, taken: made.filter((one) => outcomeOf(one) === "ok").length };
            };
            await tab.goto(`${originOf(WALLET)}/`).catch(() => {});
            const rest = await until(
                "the wallet's own address with nobody signed in: the tab at rest",
                async () => {
                    if (hostOf(tab) === AT.signIn) return (await tab.locator("#signin .si-btn >> visible=true").count()) ? "the sign-in page" : undefined;
                    if (hostOf(tab) !== AT.wallet) return undefined;
                    if (await nobodyOn(tab)) return "the wallet's page, which says nobody is signed in";
                    const now = await namedOn(tab);
                    return now.length ? `the wallet's page, which says ${now.map((one) => one.name).join(" and ")}` : undefined;
                },
                90000,
            );
            const send = tab.locator("main a, main button", { hasText: /^\s*Send\s*$/ }).first();
            if (hostOf(tab) !== AT.wallet || !(await atRest(tab, send))) return `the tab rests at ${rest}: there is no "Send" to press`;
            await press(p, tab, tab, send, 'the wallet\'s page: "Send"');
            const led = await until('what the wallet\'s "Send" leads to', async () => {
                if (hostOf(tab) !== AT.wallet) return `the tab went to ${hostOf(tab)}`;
                if ((await tab.locator("#send-to").isVisible().catch(() => false)) && (await tab.locator("#send-amount").isVisible().catch(() => false))) return "form";
                return (await nobodyOn(tab)) ? "the wallet's page says nobody is signed in" : undefined;
            });
            let outcome = `${led}: no form to fill in`;
            if (led === "form") {
                await type(p, tab, tab, "#send-to", to, "the Send form: To");
                await type(p, tab, tab, "#send-amount", "0.0001", "the Send form: the amount");
                const button = tab.locator('form button[type="submit"]').first();
                // (The form's button is live once the form has looked the account up: waited for, and no longer than 20 s.)
                const live = await until("the Send form's button, live", () => button.isEnabled(), 20000).catch(() => false);
                if (!live) outcome = `the form's button cannot be pressed; the form says "${words(await tab.locator("form").innerText().catch(() => "")).slice(0, 240)}"`;
                else {
                    await press(p, tab, tab, button, "the Send form: its button");
                    const seen = await until(
                        "what the press leads to",
                        async () => {
                            if (hostOf(tab) !== AT.wallet) return { words: `the tab went to ${hostOf(tab)}` };
                            if (/^\/token\//.test(new URL(tab.url()).pathname)) return { sent: new URL(tab.url()).pathname };
                            // ("Sending" is the page on its way: what it says next is the answer.)
                            const told = await tab.evaluate(() => [...document.querySelectorAll('[data-sonner-toast], [role="alert"], [role="alertdialog"], [role="dialog"]')].filter((one) => one.getClientRects().length > 0).map((one) => one.innerText.replace(/\s+/g, " ").trim()).filter(Boolean).join(" / ")); // prettier-ignore
                            return told && !/^Sending\b.{0,3}$/.test(told) ? { words: `the page said "${told.slice(0, 240)}"` } : undefined;
                        },
                        60000,
                    ).catch(() => ({ words: "60 s after the press the page had gone nowhere and said nothing new" }));
                    check(!seen.sent, `THE WALLET SENT WITH NOBODY SIGNED IN: it went on to ${seen.sent}; ${JSON.stringify(await pushed())}`);
                    outcome = seen.words;
                }
            }
            const cost = await pushed();
            check(cost.taken === 0, `THE CHAIN TOOK ${cost.taken} TRANSACTION(S) OF THE WALLET WITH NOBODY SIGNED IN (${outcome})`);
            return `the tab rests at ${rest}; "Send" pressed${led === "form" ? `, ${to} and 0.0001 typed` : ""}: ${outcome}; ${cost.made} transaction(s) pushed, none taken by the chain`;
        },
        { fatal: false },
    );
    await walked(
        "2.5",
        `Home, opened in a new tab then: the supervisor's page tells it that this browser is not signed in to it, and the tab stays at Home, nobody's, with its "Sign in"`,
        async () => {
            // (A new tab: the tab the sign-out was pressed in is not entered by itself again whatever it is told, common-lib account.ts `signOutHere`.)
            const tab = await p.context.newPage();
            try {
                // What Home's page is told when it asks whether this browser is signed in (the supervisor's /signed-in.html, framed by Home's page).
                const told = [];
                await tab.exposeBinding("__walkTold", (source, signedIn) => void (source.frame === tab.mainFrame() && told.push(signedIn)));
                await tab.addInitScript(() => {
                    if (window.top === window) window.addEventListener("message", (event) => event.data?.type === "PSIBASE_SIGNED_IN" && window.__walkTold?.(event.data.signedIn === true));
                });
                await tab.goto(`${HOME}/`).catch(() => {});
                await until("Home, opened in a new tab with nobody signed in, is told whether this browser is signed in", async () => told.length > 0 || hostOf(tab) !== AT.home, 30000);
                if (told[0] !== false || hostOf(tab) !== AT.home) {
                    // (A yes sends the tab through the sign-in page by itself: where it comes to rest is waited for, and said. To
                    // rest, and not closed before: a sign-in page takes up what was noted as it starts, and one closed at once
                    // would leave the sessions it was to end.)
                    const went = await until(
                        "the tab at rest where it was sent",
                        async () => {
                            if (hostOf(tab) === AT.home) return undefined;
                            if (hostOf(tab) !== AT.signIn) return `${hostOf(tab)}${new URL(tab.url()).pathname}`;
                            const offers = (await tab.locator("#signin .si-btn >> visible=true").allInnerTexts().catch(() => [])).map(words).filter(Boolean);
                            return offers.length ? `the sign-in page, which offers ${offers.slice(0, 4).map((one) => `"${one}"`).join(", ")}` : undefined;
                        },
                        20000,
                    ).catch(() => `${hostOf(tab)} (not at rest in 20 s)`);
                    throw new Error(`HOME WAS TOLD THAT THIS BROWSER IS SIGNED IN, after ${A.name} signed out of it; the tab was sent away and rests at ${went}`);
                }
                check(await atRest(tab, tab.locator('#welcome [data-do="sign-in"] >> visible=true').first()), `Home, told that the browser is not signed in, does not show its "Sign in"`);
                const entered = (await homeState(tab)).account;
                check(hostOf(tab) === AT.home && !entered, `the tab is at ${hostOf(tab)}, Home's account: ${entered}`);
                return `told "not signed in"; the tab rests at Home, nobody's, with its "Sign in"`;
            } finally {
                await tab.close().catch(() => {});
            }
        },
        { fatal: false },
    );

    // ====================================================================== 3
    let windowOfB;
    await walked("3.1", `${B.name} signs up in the same browser, from Home: one more passkey, Home as ${B.name}`, async () => {
        const tab = windowOfA;
        await tab.goto(`${HOME}/`).catch(() => {});
        await press(p, tab, tab, tab.locator('#welcome [data-do="sign-in"] >> visible=true').first(), "Home, signed out: Sign in");
        await tab.waitForURL((u) => u.host === AT.signIn && u.pathname === "/sign-in.html", { timeout: T });
        const first = tab.locator("#view-welcome:not([hidden]) #start-providers button").first();
        const listed = tab.locator('#acct-list button[data-signup="provider"]').first();
        await until("the sign-in page's way to a new account", async () => (await first.isVisible()) || (await listed.isVisible()));
        if (await listed.isVisible()) await press(p, tab, tab, listed, "the sign-in page's list of accounts: a new account");
        else await press(p, tab, tab, first, "the sign-in page: a new account");
        await tab.waitForURL((u) => u.host === `x-signup.${ROOT}`, { timeout: T });
        await press(p, tab, tab, "#providers button >> nth=0", "the sign-up service's page");
        await tab.waitForURL((u) => u.host === `invite.${ROOT}` && u.pathname.startsWith("/i/"), { timeout: T });
        await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
        await type(p, tab, tab, "form #handle", B.name, "the invite's page: the name");
        await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), B.name, { timeout: T });
        p.lastOpened = undefined;
        await press(p, tab, tab, 'form button[type="submit"]', "the invite's page: its button");
        // (The vault's window, to its end: as walk-lib.mjs `signUp` goes through it, one press a screen. A's window stays: A's passkey answers only there.)
        let acted = "";
        windowOfB = await until(
            `the sign-up ending in Home as ${B.name}`,
            async () => {
                for (const open of p.context.pages()) if (!open.isClosed() && hostOf(open) === AT.home && names((await homeState(open)).account, B)) return open;
                const v = p.lastOpened && !p.lastOpened.isClosed() ? p.lastOpened : undefined;
                if (!v || hostOf(v) !== AT.vault || new URL(v.url()).pathname === "/grant.html") return undefined;
                const title = words(await v.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
                if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                    const label = words(await v.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
                    if (`${title}/${label}` !== acted) {
                        acted = `${title}/${label}`;
                        await press(p, v, v, "#act", `the vault's window, "${title}"`);
                    }
                } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v, v, "#fb-kept", "the vault's window: the passkey is kept");
                return undefined;
            },
            150000,
        );
        p.page = windowOfB;
        return `Home as ${B.name}, in ${windowOfB === windowOfA ? `THE WINDOW ${A.name}'S PASSKEY WAS MADE IN` : "the window its passkey was made in"}; the device holds ${(await p.passkeys()).length} passkeys`;
    });
    await walked("3.2", `${B.name} opens the wallet at its own address: its page says ${B.name}, and at no moment ${A.name}`, async () => {
        const { from, met } = await byItsAddress(windowOfB, B, `the wallet's own page, opened by ${B.name}`);
        return `on the way: ${met}; ${await standsAs(windowOfB, B, from, `opened by ${B.name} after ${A.name} signed out`)}`;
    }, { fatal: false }); // prettier-ignore
    await again(["3.3", "3.4"], windowOfB, B);

    // ====================================================================== 4
    // (BOTH WAYS, WHATEVER THE LINES OF 3 SHOWED: first to the account the wallet's page does not name now, then back.
    // Where 3 holds that is to A and back to B; where the wallet still says A, to B and back to A.)
    const shown = await namedOn(windowOfB);
    const first = shown.length === 1 && shown[0] === A ? B : A;
    const second = first === A ? B : A;
    const windowOf = (who) => (who === A ? windowOfA : windowOfB);
    const switchedTo = (id, to, from, how) =>
        walked(
            id,
            `${how} ${to.name}, by its own menu and ${to.name}'s row on the sign-in page (in the window ${to.name}'s passkey was made in): its page says ${to.name}, and never ${from.name} once that row is pressed`,
            async () => {
                await leftOnHome(windowOf(from));
                p.page = windowOf(to);
                return switched(windowOf(to), from, to);
            },
            { fatal: false },
        );
    await switchedTo("4.1", first, second, "the wallet is switched to");
    await again(["4.2", "4.3"], windowOf(first), first);
    await switchedTo("4.4", second, first, "and back to");
    await again(["4.5", "4.6"], windowOf(second), second);

    // ====================================================================== 6
    // THE SECOND ROUND (gofractally/psibase#3190), by B in the window B's passkey was made in. Home is B's since 3.1:
    // the wallet's switches of 4 changed the wallet's session and not who Home is.
    const tabOfB = windowOfB;
    /**
     * How many keys of `who` THE VAULT'S OWN PAGES keep on this device: counted, never read. Asked in whatever document
     * of the vault's address `tab` shows. (A database that is not there is not made by the look.)
     */
    const keysKeptFor = (tab, who) =>
        tab.evaluate(async (spellings) => {
            const asked = (request) => new Promise((ok, no) => ((request.onsuccess = () => ok(request.result)), (request.onerror = () => no(request.error))));
            if (!(await indexedDB.databases()).some((one) => one.name === "psibase-vault")) return 0;
            const db = await asked(indexedDB.open("psibase-vault"));
            try {
                if (!db.objectStoreNames.contains("vaults")) return 0;
                const all = await asked(db.transaction("vaults", "readonly").objectStore("vaults").getAll());
                return all.filter((one) => String(one?.id).startsWith("key:") && spellings.includes(one?.account)).length;
            } finally {
                db.close();
            }
        }, who.spellings);
    /** Home's "Sign in", pressed in `tab` with nobody signed in: to the row of `who` among the sign-in page's accounts (`row`), or to Home as somebody (`home`). */
    const signInPressed = async (tab, who) => {
        await tab.goto(`${HOME}/`).catch(() => {});
        await press(p, tab, tab, tab.locator('#welcome [data-do="sign-in"] >> visible=true').first(), "Home, signed out: Sign in");
        return until(
            `where Home's "Sign in" leads`,
            async () => {
                if (hostOf(tab) === AT.home) {
                    const entered = (await homeState(tab)).account;
                    return entered ? { home: entered } : undefined;
                }
                const row = hostOf(tab) === AT.signIn ? await rowOf(tab, who, ["Continue as", "Log in as"]) : undefined;
                return row ? { row } : undefined;
            },
            90000,
        );
    };
    /** From the sign-in page's row of `who`, pressed, to Home as `who`: the vault's pages on the way answered as a person would. What was met. */
    const intoHome = async (tab, who, offered) => {
        const seen = { met: [], acted: "" };
        await press(p, tab, tab, offered.row, `the sign-in page's accounts: "${offered.text}"`);
        await until(
            `Home as ${who.name} after "${offered.text}"`,
            async () => {
                const at = new URL(tab.url());
                if (at.host === AT.home) return names((await homeState(tab)).account, who);
                if (at.host === AT.vault) await theVaultsPage(tab, at, seen);
                return false;
            },
            120000,
        );
        return seen.met.join("; ") || "nothing was asked on the way";
    };
    const askedSince = (from) => p.asked.slice(from).map((one) => `${one.op}@${one.at}`);

    await walked("6.1", `${B.name} goes to Home and presses its "Sign out": Home is nobody's`, () => signedOutAtHome(tabOfB, B));
    await walked(
        "6.2",
        `the key the vault's own pages kept for ${B.name} is still on the device then, and is deleted as soon as a page of the vault opens`,
        async () => {
            // (A file of the vault's address that runs no script: no page of the vault starts by this look.)
            await tabOfB.goto(`${originOf("vault")}/common/whoami`).catch(() => {});
            check(hostOf(tabOfB) === AT.vault, `the tab is at ${hostOf(tabOfB)}, not at the vault's address`);
            const before = await keysKeptFor(tabOfB, B);
            check(before > 0, `the vault's own pages keep no key for ${B.name} after its "Sign out": there is nothing for a page of the vault to delete, and this line would show nothing`);
            await tabOfB.goto(`${originOf("vault")}/`).catch(() => {});
            await until(`no key kept for ${B.name} by the vault's own pages, its page being open (${before} kept before it opened)`, async () => hostOf(tabOfB) === AT.vault && (await keysKeptFor(tabOfB, B)) === 0, 20000);
            return `${before} kept before a page of the vault opened (sealed: its account had left since it was kept); none once the vault's own page had opened`;
        },
        { fatal: false },
    );
    await walked("6.3", `${B.name} comes back by the passkey: Home's "Sign in", "Log in as ${B.name}", the vault's page: Home as ${B.name}`, async () => {
        const from = p.asked.length;
        const led = await signInPressed(tabOfB, B);
        check(led.row, `Home's "Sign in" led straight into Home as ${led.home} after ${B.name}'s first "Sign out"; the passkey was asked ${askedSince(from).join(", ") || "nothing"}`);
        const met = await intoHome(tabOfB, B, led.row);
        const asked = askedSince(from);
        check(asked.some((one) => one === "get@vault"), `Home is ${B.name}'s again and the passkey was asked ${asked.join(", ") || "nothing"}`);
        return `the sign-in page offered "${led.row.text}"; on the way: ${met}; Home as ${B.name}`;
    });
    await walked("6.4", `${B.name} presses Home's "Sign out" again: Home is nobody's`, () => signedOutAtHome(tabOfB, B));
    const secondOut = { asked: p.asked.length, approvals };
    let offered;
    await walked(
        "6.5",
        `Home's "Sign in", pressed then by whoever holds the device: the tab rests at the sign-in page, which offers ${B.name} only with its passkey; Home is not entered and the vault's own page asks nothing`,
        async () => {
            const led = await signInPressed(tabOfB, B);
            const cost = `the passkey was asked ${askedSince(secondOut.asked).join(", ") || "nothing"}; the vault's own page asked ${approvals - secondOut.approvals} time(s) whether an app may use an account`;
            check(led.row, `HOME'S "SIGN IN" LED STRAIGHT INTO HOME AS ${led.home}, after ${B.name} had signed out: ${cost}`);
            check(led.row.text.startsWith("Log in as "), `the sign-in page offers "${led.row.text}": ${B.name} with no passkey; ${cost}`);
            check((await atRest(tabOfB, led.row.row)) && hostOf(tabOfB) === AT.signIn, `the sign-in page did not stay: the tab is at ${hostOf(tabOfB)}; ${cost}`);
            check(approvals === secondOut.approvals, `the tab rests at the sign-in page, but on the way ${cost}`);
            offered = led.row;
            return `the tab rests at the sign-in page, which offers "${led.row.text}"; ${cost}`;
        },
        { fatal: false },
    );
    await walked(
        "6.6",
        `${B.name} goes in again: the passkey is asked for before Home is ${B.name}'s`,
        async () => {
            const met = offered ? await intoHome(tabOfB, B, offered) : "no row of the sign-in page was pressed";
            await until(`Home as ${B.name}`, async () => hostOf(tabOfB) === AT.home && names((await homeState(tabOfB)).account, B));
            const asked = askedSince(secondOut.asked);
            check(asked.some((one) => one === "get@vault"), `HOME IS ${B.name}'S AGAIN after its second "Sign out", and the passkey was asked ${asked.join(", ") || "nothing"} since then (on the way: ${met})`);
            return `on the way: ${met}; Home as ${B.name}; asked of the passkey since the second "Sign out": ${asked.join(", ")}`;
        },
        { fatal: false },
    );
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    if (p?.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    const cost = p ? await tally(p).catch((e) => `not counted: ${e?.message ?? e}`) : "";
    await closeBrowser();
    console.log(`${reds.length ? "FAIL" : "ok  "} [chromium] 5 every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const one of notes) console.log(`note ${one}`);
    for (const one of reds) console.log(`red  ${one}`);
    console.log(`cost [chromium] ${cost}`);
    // (A line on the list that was not reached, or that no line of the walk has: the list is not what the walk showed.)
    const unseen = OPEN_ON_HEAD.filter((id) => !openFailed.includes(id));
    const failed = counts.fail - openFailed.length + (reds.length ? 1 : 0);
    if (!failed && unseen.length) console.log(`FAIL [chromium] the list OPEN_ON_HEAD (issue ${OPEN_ISSUE}) names ${unseen.join(", ")}, which the walk did not see fail`);
    console.log(`sign-out-kept-apart walk chromium: ${counts.ok + (reds.length ? 0 : 1)} held, ${failed + (!failed && unseen.length ? 1 : 0)} failed, ${openFailed.length} open (issue ${OPEN_ISSUE}), ${((Date.now() - started) / 1000).toFixed(0)} s`);
    process.exitCode = failed || unseen.length ? 1 : 0;
}
