// publish.mjs: THE FILES PAGE'S "Publish", AS ONE PERSON MEETS IT: in Home, and then at the Files page's own
// address. A walk on a chain, in Chromium with a virtual passkey device.
//
// LAST RUN ON: NO SET, AS IT STANDS NOW. (As it stood before it was restated for the mends of
// gofractally/psibase#3417 and #3419: the rehearsal set, its packages built at 0e8e23331e, the night of 26 Dec 2026,
// Chromium.) (This line is written anew after each run that is kept: which set, and the day.)
// IT NEEDS a set that holds the Files page of d0042c676d or later: the banner of the folder `site` with its one
// button "Publish", and the Accounts app's question for it. AND A SET ON WHICH TWO FILED FAULTS ARE MENDED
// (gofractally/psibase#3417: Home puts the Accounts app's question up at the first press; #3419: the Accounts app has
// a page for its question, `approve.html`). On a set without those mends the walk is red at step 4 or step 5.
//
// THE PERSON keeps the files of a website in the folder `site` of their files. `<account>.<network>` shows what
// they PUBLISHED, which is not what is kept until they press Publish; whether Files may publish is the Accounts
// app's question, and theirs to answer.
//
// IN HOME (the dock):
//    1. a person signs up by passkey and is in Home;
//    2. their address, `<account>.<network>`, before anything is published: the page "Nothing here yet" (the
//       address is opened in a new tab each time the walk reads it; a node that asks its visitors to sign in takes
//       that tab to the sign-in page first, and where the page asks which account the address is to see, the
//       person says theirs: how often, which screen asked and its words are told, not held);
//    3. Files in Home: the folder `site` is made, an index.html put in it; the banner says nothing is published
//       and offers Publish;
//    4. THE ONE PRESS: Publish, by somebody who has not opened the Accounts app's page in this load of Home. HELD:
//       Home's own window comes up over the page for the Accounts app's question, and takes a press (it was open
//       for #3417, which is mended: Home asks the store and the chain about that account itself, and then puts
//       the page up);
//    5. UNDER THAT WINDOW'S BAR is the Accounts app's question, by the plugin's own words. HELD (it was open for
//       #3419, which is mended: the Accounts app has a page for it). Then the window is closed by its drawn "×",
//       nothing answered: the window goes, and Files says the question was not answered;
//    6. THE PERSON'S OWN WAY to a question that waits, the Accounts app itself: the dock menu's "Account settings"
//       shows the request that waits as the one thing on the Accounts app's page; "Allow"; back on Files, Publish:
//       no window and no passkey; the banner says the address shows these files, with a link and no button; the
//       address shows the index.html; and a browser that is NOBODY, given that address, is taken to the sign-in
//       page, which names the address it is opening (the account has not made its pages public, and nothing in
//       this walk does);
//    7. the file is changed: the banner says the address shows what was published before, and it does;
//    8. Publish, Home's window closed again with nothing answered, and "Don't allow" on the Accounts app's own
//       page: the next press of Publish asks nothing and says in one line that the person did not allow it;
//       nothing is published;
//    9. Publish once more, and Home's window is closed by its drawn "×", nothing answered: the page says the
//       question was not answered and how to be asked again; nothing is published. (Home offers, in its own bar,
//       to block an app whose request comes less than 2 s after its one before was put up or ended, and a walk
//       may press sooner than that. Where that bar is up it lies over the window's head and its "×",
//       gofractally/psibase#3421: that is TOLD, with the bar's words and the time by the walk's own clock, and
//       the person answers the bar first, "Not now". Where no bar is up the "×" is pressed at once.)
//   10. the request that waits, "Always trust …" ticked, "Allow"; back on Files, Publish: published;
//   11. the file is changed again, Publish: NOTHING IS ASKED of the person, and it is published;
//   12. the Accounts app's address typed: its page lists that standing word under Services; "Remove" takes it away
//       (with it standing nothing is asked, and the next step is about the question).
// AT THE PAGE'S OWN ADDRESS:
//   13. Files at its own address: the file is changed; Publish; the page shows the Accounts app's question as one
//       line with the one button "Continue", which goes to the Accounts app's question. HELD (it was open for
//       #3419): the tab comes to rest at a page that shows the question, by the plugin's own words. It is not
//       answered there. THE PERSON'S OWN WAY again: the Accounts app's address typed, the request the one thing
//       there, "Always trust …" ticked, "Allow"; Files' address typed: the banner still offers Publish; it is
//       pressed again, and it is published;
//   14. the Accounts app's own sign-in in this browser is ended, by the sign-in page's "Log out of
//       accounts.<network>?" and its press "Log out";
//   15. Files at its own address: the file is changed; Publish; with the standing word nothing is asked, and the
//       page says in one line that this browser is not signed in to accounts as the person; nothing is published;
//   16. the Accounts app's address is typed and the person says which account it is to see; back on Files, Publish:
//       published, with no question.
// THE QUESTION ANSWERED WHERE IT IS FIRST SHOWN (the Accounts app's page for its question, `approve.html`,
// gofractally/psibase#3419: the same sheet as on the Accounts app's own page, for the one request):
//   17. IN HOME AGAIN. The standing word of step 13 is taken away first, as in step 12 (with it standing nothing is
//       asked). Files in Home: the file is changed; Publish; Home's window comes with the question, and "Allow" is
//       pressed UNDER THE WINDOW'S BAR. HELD: with that one press the window goes, the banner says the address
//       shows these files, and it does;
//   18. AT THE PAGE'S OWN ADDRESS AGAIN. Files at its own address: the file is changed; Publish; "Continue". HELD:
//       the question is on the Accounts app's page for it, which is the tab's own page there and is not handed to
//       Home; "Allow", pressed on that page: it says "Allowed" and "Go back to @ipfs and try again.", with the one
//       way on "Back to @ipfs", which leads to Files' first page, the person's own files (the hop that brought the
//       person carried no place to go back to); the folder is opened, Publish: published, with no question.
//
// WHAT IS HELD, AND HOW. Every line that holds something is a `hold` of Supervisor ui e2e/hold-lines.mjs: what was
// READ, what is held, and a wrong expectation of its own; the lines are counted, and a whole walk makes HOLDS_WHOLE
// of them: a line not reached fails the walk at its count. PLANTS=1: the wrong-expectation lines (that file says
// what such a run shows, and what not). The words held are the pages' own, as the person reads them: the banner's
// (Ipfs ui src/lib/words.ts), the question's (the Accounts app's plugin), Home's, the sign-in page's.
//
// THREE OF THE HOLD LINES WERE THE WALK'S OPEN CHECKS, each for a filed fault that is mended. No open check is left.
//   gofractally/psibase#3417, step 4. Home put another app's question over the page only for an app it may frame,
//     and of the Accounts app, which is in nobody's list, it knew that only once the person had asked for that
//     app's own page in this load of Home: at a first press its bar said that accounts "is not one of your apps".
//     The line holds Home's window, up and taking a press, at the first press.
//   gofractally/psibase#3419, steps 5 and 13. The Accounts app had no page for its question: Home's window (step
//     5) and the hop "Continue" makes at a page's own address (step 13) both went to an address the node answered
//     with "Not found". Each line holds THE QUESTION BY THE PLUGIN'S OWN WORDS AND NOTHING OF A LAYOUT: the
//     sentence, its one line, a box to tick called by the "Always trust …" words, and the two presses "Allow" and
//     "Don't allow", read from whatever page is there (under the window's bar; anywhere in the tab). Step 6 holds
//     of that same reading that it lacks nothing where the question is drawn on the Accounts app's own page.
//
// WHAT IS PRESSED is what a person can see, where it is drawn: the pages' buttons, and the dock's own menus (the
// account's, with "Account settings"; the network's, with the apps that are open). TWO THINGS STAND IN for what a
// walk has no hands for: the file a person picks is handed to the browser's own file chooser, which "Upload files"
// opens; and the passkey is Chromium's virtual device. An address a person would type or open in a new tab is typed.
//
// NOT WALKED HERE: a narrow window; WebKit; an account whose name is stored hashed (the name is drawn readable on
// purpose: its address is `<name>.<network>`); a folder inside `site`; taking pages down; making an account's pages
// public (no page offers it yet); `psibase files deploy`. AND, OF THE QUESTION ANSWERED WHERE IT IS FIRST SHOWN,
// all but "Allow" (steps 17 and 18): the box there and "Don't allow" there, under the bar of Home's window (with
// Files' "You did not allow …" at that same press) and on the page "Continue" goes to (with its "Not allowed"). In
// steps 5, 8, 9 and 13 the question is shown and LEFT UNANSWERED, and it is answered on the Accounts app's own page.
//
//   PSIBASE_CA=<the DIRECTORY of the walk's CA> PSIBASE_HOST=<the network's name> PLAYWRIGHT_CORE=<a directory that
//   holds node_modules/playwright-core> WALK=<this file> [PLANTS=1] [SHOTS=<a folder for pictures>]
//       node <Supervisor ui e2e>/production-signed-log.mjs <build-dir> <https-port>
//   or, on a chain that is up with sign-up open:   node publish.mjs <https-port>   (signin-lib.mjs says what it takes)
import { holdLines } from "../../../Supervisor/ui/e2e/hold-lines.mjs";
import { S, SIGN_IN, T, accounts, check, done, person, prompts, readableName, root, sessionSub, signUp, snap, step, toFirstScreen, visible } from "../../../Supervisor/ui/e2e/signin-lib.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";

/** The Files app and the Accounts app, by their accounts. */
const FILES = "ipfs";
const ACCOUNTS = "accounts";
const HOME = `${S}://home.${root}`;
/** The network's name as a page writes it: its host, without the port. */
const NETWORK = root.replace(/:\d+$/, "");

/**
 * THE HOLD LINES A WHOLE WALK MAKES: the lines of `hold` below, each made once, by counting them. Steps 1 to 3 make
 * 4 (1, 1 and 2); then, of steps 4 to 18 in their order: 1, 3, 8, 2, 4, 3, 5, 3, 2, 9, 2, 2, 3, 3 and 5.
 */
const HOLDS_WHOLE = 4 + 1 + 3 + 8 + 2 + 4 + 3 + 5 + 3 + 2 + 9 + 2 + 2 + 3 + 3 + 5;
const lines = holdLines({ whole: HOLDS_WHOLE });
const { hold } = lines;

// (A readable name, on purpose: the account's address is the name itself.)
const A = readableName("pb1");
accounts({ A });
/** The person's address, and its name as the banner writes it. */
const SITE = `${S}://${A}.${root}/`;
const SITE_NAME = `${A}.${NETWORK}`;
/** The folder `site` of the person's files, at the Files page's own address; and the Accounts app's own address. */
const SITE_FOLDER = `${S}://${FILES}.${root}/@${A}/site/`;
const ACCOUNTS_ADDRESS = `${S}://${ACCOUNTS}.${root}/`;

// ------------------------------------------------------------------ the words a person reads
const KEEPS = "This folder keeps the files of your website.";
const SHOWS = {
    none: `Nothing is published: ${SITE_NAME} shows no pages. Publish shows these files there. The address opens the folder's index.html.`,
    same: `Published: ${SITE_NAME} shows these files.`,
    differs: `Not published as it is now: ${SITE_NAME} shows what was published before. Publish shows these files there instead.`,
};
const QUESTION = `Allow ${FILES} to publish the pages of ${A}?`;
const DOES = `Everyone who opens ${A} gets these pages.`;
const ALWAYS = `Always trust ${FILES} to publish the pages of ${A}`;
const DECLINED = `You did not allow ${FILES} to publish the pages of ${A}.`;
/** The question as the Accounts app's plugin hands it to the page that asked (its own sentence: who needs the answer, then the question). */
const SENTENCE = `Accounts needs your OK: ${QUESTION}`;
const NOT_ANSWERED = `Not published: the question “${SENTENCE}” was not answered. Press Publish to be asked again.`;
/** What Files says under its banner where the Accounts app is not signed in as the person in this browser (Ipfs ui src/lib/words.ts `whyNotPublished`: the app is named as a person reads it, "Accounts", not by its account). */
const NOT_SIGNED_IN = `Not sent: this browser is not signed in to Accounts as ${A}. Sign in to Accounts as ${A} and publish again, or publish from Files inside Home.`;
const STANDING = `Remove ${FILES} from the apps you always trust to publish the pages of ${A}`;
/** The tabs of the Accounts app's page, as it draws them for the person's own account. */
const TABS = ["Profile", "Services"];
/** The banner as it is held: its state, its two lines, the link, the button, and what is said under it. */
const banner = (state, more = {}) => ({ state, keeps: KEEPS, shows: SHOWS[state], link: state === "none" ? null : `Open ${SITE_NAME}`, button: state === "same" ? null : "Publish", refused: null, asked: null, goesOn: null, ...more });
/** The question as it is held: the Accounts app's sentence, its one line, the box and the two presses. */
const question = (ticked) => ({ question: QUESTION, does: DOES, always: `${ALWAYS}: ${ticked ? "ticked" : "not ticked"}`, presses: ["Allow", "Don't allow"] });
/** The Accounts app's page as it is held: with a request waiting that request is the one thing on it; with none it draws its tabs. */
const WAITS = { request: question(false), tabs: [] };
const NOTHING_WAITS = { request: null, tabs: TABS };

/** The question by the plugin's own words, as a line that holds it names what it reads. */
const ASKS_IN_WORDS = `its sentence, its one line, the box "Always trust …", "Allow" and "Don't allow"`;

// ------------------------------------------------------------------ the website's one file, as it is changed
const HEADINGS = ["the first page", "the second page", "the third page", "the fourth page", "the fifth page", "the sixth page", "the seventh page"];
const pageOf = (heading) => Buffer.from(`<!doctype html><meta charset="utf-8"><title>${heading}</title><h1>${heading}</h1>\n`);
/** What the address shows when it shows the index.html with `heading`; and when it shows no pages. */
const shows = (heading) => ({ says: null, heading });
const NOTHING_YET = { says: "Nothing here yet", heading: A };

// ------------------------------------------------------------------ what is read
/** `read` is asked again until `ok` says yes of what it gave, `ms` at the most. Gives the last reading either way: the hold after it says what was read. */
const settle = async (p, read, ok, ms = T) => {
    let last = null;
    for (const end = Date.now() + ms; ; ) {
        last = await read().catch(() => null);
        if ((last !== null && ok(last)) || Date.now() > end) return last;
        await p.page.waitForTimeout(100);
    }
};
/** A place, in words: its host's first name and its path. (Never what follows the path: an address may carry a request's id there.) */
const placeSaid = (address) => {
    const at = new URL(address);
    return `${at.host.split(".")[0]}${at.pathname}`;
};
/** A tab's road: the places its main frame went by, one after the other. */
const roadOf = (visited) =>
    visited
        .map(placeSaid)
        .filter((place, i, all) => place !== all[i - 1])
        .join(" > ");
/** How often the sign-in page asked, on the way to the person's address, which account that address is to see. Told at the walk's end. */
let siteAsked = 0;
/** The screen of the sign-in page that asked it the first time, and its words as drawn (240 characters of them at most). Told with it. */
let siteAskedBy = null;
/** Both, in words: TOLD, and held by nothing (whether a person's own address stands behind the sign-in is the node's rule for who may read). */
const siteAskedSaid = () => `${siteAsked} time(s)${siteAskedBy ? `; the screen that asked: ${siteAskedBy.view}, at ${siteAskedBy.at}, which says "${siteAskedBy.words}"` : ""}`;
/**
 * WHAT THE PERSON'S ADDRESS SHOWS NOW, opened in a new tab of their browser: the small line over the heading of the
 * page for an address with no pages ("Nothing here yet"; none on a page of their own), and the heading.
 *
 * A NODE THAT ASKS ITS VISITORS TO SIGN IN takes the tab to the sign-in page first. Where that page asks which
 * account the address is to see, the person says theirs, once (`siteAsked` counts it); the page read is the one at
 * the address, never the sign-in page's.
 */
const siteShows = async (p) => {
    const tab = await p.context.newPage();
    const mine = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`;
    // (The page for an address with no pages asks the node two things through its own host once its heading is
    // drawn, `/proxy/<service>/graphql` (CommonApi common/default-pages/page.js): the tab is not closed with one of
    // them under way.)
    let asked = 0;
    const underWay = new Set();
    tab.on("request", (request) => {
        if (!/^\/proxy\/[^/]+\/graphql$/.test(new URL(request.url()).pathname)) return;
        asked += 1;
        underWay.add(request);
    });
    tab.on("requestfinished", (request) => underWay.delete(request));
    tab.on("requestfailed", (request) => underWay.delete(request));
    try {
        await tab.goto(SITE, { waitUntil: "load", timeout: T }).catch(() => undefined);
        let said = false;
        for (const end = Date.now() + 2 * T; ; ) {
            const at = new URL(tab.url());
            if (at.host === `${A}.${root}` && !at.pathname.startsWith("/common/")) {
                // (The page for an address with no pages writes the account into its heading by a script of its own.)
                const read = await tab.evaluate(() => ({ says: document.querySelector("p.eyebrow")?.textContent.trim() ?? null, heading: (document.querySelector("h1")?.textContent ?? "").trim() })).catch(() => null);
                if (read && !["", "This account"].includes(read.heading)) {
                    if (read.says !== null) for (const wait = Date.now() + 10000; Date.now() < wait && !(asked >= 2 && underWay.size === 0); ) await tab.waitForTimeout(100);
                    return read;
                }
            }
            if (Date.now() > end) {
                const views = await tab.evaluate(() => [...document.querySelectorAll(".si-view")].filter((view) => !view.hidden).map((view) => view.id)).catch(() => []);
                throw new Error(`${SITE_NAME} did not come up in ${(2 * T) / 1000} s: the tab is at ${at.host}${at.pathname}${views.length ? `, where the sign-in page shows ${views.join(", ")}` : ""}`);
            }
            if (!said && at.host === `supervisor.${root}` && (await visible(tab, mine))) {
                siteAskedBy ??= await tab
                    .evaluate(() => {
                        const view = [...document.querySelectorAll(".si-view")].find((one) => !one.hidden);
                        // (What is DRAWN of the screen: `innerText`, which leaves out what the screen keeps hidden.)
                        return { view: view?.id ?? "(no screen)", at: `${location.host.split(".")[0]}${location.pathname}`, words: (view?.innerText ?? "").replace(/\s+/g, " ").trim().slice(0, 240) };
                    })
                    .catch(() => null);
                await tab.click(mine);
                said = true;
                siteAsked += 1;
            }
            await tab.waitForTimeout(150);
        }
    } finally {
        await tab.close();
    }
};
/**
 * WHAT A BROWSER THAT IS NOBODY GETS AT THE PERSON'S ADDRESS: a browser of its own (no account, no session, nothing
 * kept) has the address typed into it. `held`: where its tab comes to rest (the same place and the same reading at
 * two looks a second apart, 20 s at most), the screen of the sign-in page shown there, and that screen's line that
 * names the address being opened (sign-in.html `#destination`); each null where it is not there. `told`: by which
 * road, and the words that stand there.
 *
 * THE RULE THIS IS HELD BY: an account that has not made its pages public shows them to nobody who is not signed in
 * (a test of the service pins both sides); nothing in this walk makes them public.
 */
const nobodyGets = async () => {
    const nobody = await person("N", true);
    nobody.visited.length = 0;
    await nobody.page.goto(SITE, { waitUntil: "load", timeout: T }).catch(() => undefined);
    const look = () =>
        nobody.page
            .evaluate(() => {
                const said = (node) => (node ? (node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
                const view = [...document.querySelectorAll(".si-view")].find((one) => !one.hidden);
                const opening = document.getElementById("destination");
                return {
                    screen: view?.id ?? null,
                    opening: view && opening && !opening.hidden && view.contains(opening) ? said(opening.querySelector(".si-dest-text")) : null,
                    // (Of a screen of the sign-in page, what is DRAWN: `innerText`, which leaves out what the screen keeps hidden.)
                    words: view ? (view.innerText ?? "").replace(/\s+/g, " ").trim().slice(0, 240) : null,
                    over: said(document.querySelector("p.eyebrow")),
                    heading: said(document.querySelector("h1")),
                };
            })
            .catch(() => null);
    let read = null;
    let before = "";
    for (const end = Date.now() + 20000; Date.now() < end; ) {
        read = await look();
        const now = `${nobody.page.url()} ${JSON.stringify(read)}`;
        if (read && now === before) break;
        before = now;
        await nobody.page.waitForTimeout(1000);
    }
    return {
        held: { rests: placeSaid(nobody.page.url()), screen: read?.screen ?? null, opening: read?.opening ?? null },
        told: `its tab went by ${roadOf(nobody.visited) || "nowhere"}; there stands ${read?.screen ? `the sign-in page's screen ${read.screen}: "${read.words ?? ""}"` : `a page headed "${read?.heading ?? ""}"${read?.over ? ` under "${read.over}"` : ""}`}`,
    };
};
/** The banner of the folder `site`, as the page draws it; null: none is drawn. */
const bannerOf = (files) =>
    files.evaluate(() => {
        const drawn = document.querySelector('[data-testid="site-banner"]');
        if (!drawn) return null;
        const said = (node) => (node ? (node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
        const button = drawn.querySelector('[data-testid="publish-site"]');
        return {
            state: drawn.dataset.state,
            keeps: said(drawn.querySelector("p")),
            shows: said(drawn.querySelector('[data-testid="site-shown"]')),
            link: said(drawn.querySelector('[data-testid="open-site"]')),
            button: button ? `${said(button)}${button.disabled ? ", which cannot be pressed" : ""}` : null,
            refused: said(drawn.querySelector('[data-testid="publish-refused"]')),
            asked: said(drawn.querySelector('[data-testid="publish-asked"] span')),
            goesOn: said(drawn.querySelector('[data-testid="publish-continue"]')),
        };
    });
/** What Files says under its banner, whichever of its two lines it is. */
const underBanner = (b) => b?.asked ?? b?.refused ?? "(nothing)";
/** The files listed in the folder that is open, by their names. */
const rowsOf = (files) => files.evaluate(() => [...document.querySelectorAll('[data-testid="file-row"]')].map((row) => row.dataset.name));
/** Whether Home's window with another app's question is up (Home ui main.ts "ASKING"); never at a page's own address, which has none. */
const askShown = (tab) => tab.evaluate(() => document.getElementById("ask")?.hidden === false).catch(() => false);
/** Whether that window takes a press: it is past the moment in which it takes none, and the owning app's page under its bar has come up. */
const askReady = (tab) =>
    tab
        .evaluate(() => {
            const ask = document.getElementById("ask");
            const frame = ask?.querySelector("#ask-body iframe");
            return !!ask && !ask.hidden && !ask.classList.contains("hold") && !!frame && !frame.hidden && frame.dataset.waiting === undefined && !frame.hasAttribute("inert");
        })
        .catch(() => false);
/**
 * HOME'S WINDOW with another app's question, as it is at this look (Home ui main.ts `ask`): the two lines of its
 * bar, its close as drawn and as called, and, where the owning app's page is not there, Home's own words in its
 * place (`noPage`: the sentences, and the presses). Null: the window is not up.
 */
const windowOf = (tab) =>
    tab
        .evaluate(() => {
            const ask = document.getElementById("ask");
            if (!ask || ask.hidden) return null;
            const said = (node) => (node ? (node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
            const none = ask.querySelector("#ask-body .waiting");
            const x = document.getElementById("ask-x");
            return {
                who: said(document.getElementById("ask-app")),
                why: said(document.getElementById("ask-why")),
                close: x ? { drawn: said(x), called: x.getAttribute("aria-label") } : null,
                noPage: none ? { says: [...none.querySelectorAll("p")].map(said), presses: [...none.querySelectorAll("button")].map(said) } : null,
            };
        })
        .catch(() => null);
/** What the question is, by the plugin's own words: the names `lacksOfQuestion` gives them. */
const ALL_OF_IT = ["the question's sentence", "its one line", `the box "Always trust …"`, `"Allow"`, `"Don't allow"`];
/**
 * THE ACCOUNTS APP'S QUESTION BY THE PLUGIN'S OWN WORDS, AND NOTHING OF A LAYOUT: whether `where` (a tab; a frame)
 * says the question's sentence and its one line, has a box to tick that is called by the plugin's words for it,
 * and has the two presses "Allow" and "Don't allow". Gives what it LACKS of those, by `ALL_OF_IT`'s names: none
 * where the question is there whole, all of them where there is no page.
 */
const lacksOfQuestion = async (where) => {
    if (!where) return [...ALL_OF_IT];
    const text = ((await where.locator("body").innerText({ timeout: 5000 }).catch(() => "")) ?? "").replace(/\s+/g, " ");
    const has = (role, name) =>
        where
            .getByRole(role, { name, exact: true })
            .count()
            .then((n) => n > 0)
            .catch(() => false);
    const there = [text.includes(QUESTION), text.includes(DOES), await has("checkbox", ALWAYS), await has("button", "Allow"), await has("button", "Don't allow")];
    return ALL_OF_IT.filter((_, i) => !there[i]);
};
/**
 * HOME'S OWN SMALL BAR under its top bar (Home ui main.ts `drawBar`), as it is at this look: what it says, its
 * presses, whether it is still moving (it drops in from under the top bar), and where its upper edge, its first
 * sentence's and the top bar's lower edge are, in px from the window's top. Null: no bar is up.
 */
const barOf = (tab) =>
    tab
        .evaluate(() => {
            const bar = document.getElementById("bar");
            if (!bar || bar.hidden) return null;
            const said = (node) => (node ? (node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
            const first = bar.querySelector("b") ?? bar;
            return {
                says: said(bar.querySelector("#refused") ?? bar.querySelector("span")),
                presses: [...bar.querySelectorAll("button")].map(said),
                moving: bar.getAnimations({ subtree: true }).some((one) => one.playState === "running"),
                top: Math.round(bar.getBoundingClientRect().top),
                firstLine: Math.round(first.getBoundingClientRect().top),
                under: Math.round(document.getElementById("top").getBoundingClientRect().bottom),
            };
        })
        .catch(() => null);
/** That bar ONCE IT HAS COME TO REST: nothing of it moving, and at the same place at two looks. 5 s at the most; null where no bar came. */
const barAtRest = async (p) => {
    let before = null;
    return settle(
        p,
        () => barOf(p.page),
        (now) => {
            const rests = !now.moving && before !== null && before.top === now.top && before.firstLine === now.firstLine;
            before = now;
            return rests;
        },
        5000,
    );
};

// ------------------------------------------------------------------ what is pressed
/**
 * "Upload files", the file picked (the browser's own chooser is handed it), the page's dialog and its "Upload": the
 * folder's index.html is `heading`'s page from here. Gives what the dialog said of it.
 */
const putIndex = async (p, files, heading) => {
    const [chooser] = await Promise.all([p.page.waitForEvent("filechooser", { timeout: T }), files.click('[data-testid="upload-files"]')]);
    await chooser.setFiles({ name: "index.html", mimeType: "text/html", buffer: pageOf(heading) });
    await files.waitForSelector('[data-testid="upload-dialog"]', { timeout: T });
    await files.waitForFunction(() => document.querySelector('[data-testid="confirm-upload"]')?.disabled === false, null, { timeout: T });
    const said = ((await files.innerText('[data-testid="upload-dialog"]')) ?? "").replace(/\s+/g, " ").trim();
    await files.click('[data-testid="confirm-upload"]');
    await files.waitForSelector('[data-testid="upload-dialog"]', { state: "detached", timeout: T });
    return said;
};
/** The file is changed to `heading`'s page, and the banner says the address does not show what is kept (`state`: "none" before anything was published, "differs" after). Gives the banner. */
const changed = async (p, files, heading, state = "differs") => {
    await putIndex(p, files, heading);
    const now = await settle(p, () => bannerOf(files), (b) => b.state === state && b.button === "Publish");
    check(now?.state === state && now.button === "Publish", `with the index.html changed to "${heading}" the banner is ${JSON.stringify(now)}: Publish is not offered for it`);
    return now;
};
/** THE WALK'S OWN CLOCK, for one told line of step 9: when Publish was last pressed, and when Home's window was last left; null before the first. */
let pressedAt = null;
let windowLeftAt = null;
/**
 * "Publish" IS PRESSED, and what came of it is looked for until one of these is so: Home's window with another
 * app's question is up and takes a press (`question`); Home's window is up and says, in Home's own words, that the
 * owning app's page is not there (`window`: the window as read); or the press is over (the button no longer reads
 * "Publishing…") and the banner says something under itself or says the address shows these files. `seen`: whether
 * Home's window was up at any look. `banner`: as it was read last.
 */
const publish = async (p, files, ms = 2 * T) => {
    await files.click('[data-testid="publish-site"]');
    pressedAt = Date.now();
    // (The press landed: the button cannot be pressed again, or is gone.)
    await files.waitForFunction(() => document.querySelector('[data-testid="site-banner"] [data-testid="publish-site"]')?.disabled !== false, null, { timeout: T });
    let seen = false;
    for (const end = Date.now() + ms; ; ) {
        const up = await askShown(p.page);
        seen ||= up;
        const now = await bannerOf(files).catch(() => null);
        if (up && (await askReady(p.page))) return { question: true, seen, banner: now };
        const shown = up ? await windowOf(p.page) : null;
        if (shown?.noPage) return { question: false, seen, banner: now, window: shown };
        if (!up && now && !String(now.button).startsWith("Publishing") && (now.refused !== null || now.asked !== null || now.state === "same")) return { question: false, seen, banner: now };
        check(Date.now() < end, `${ms / 1000} s after "Publish" nothing came of it: Home's window is ${up ? `up and takes no press (${JSON.stringify(shown)})` : "not up"}, and the banner is ${JSON.stringify(now)}`);
        await p.page.waitForTimeout(100);
    }
};
/** The banner once the press of Publish is over and Home's window is gone, as it is read then. */
const afterAnswer = (p, files) => settle(p, async () => ((await askShown(p.page)) ? null : await bannerOf(files)), (b) => !String(b.button).startsWith("Publishing") && (b.refused !== null || b.asked !== null || b.state === "same"), 2 * T);

/**
 * AN APP'S PAGE AT ITS OWN ADDRESS, entered as the person: the tab is on its way there, and `ready` says when the
 * page is up. Where the sign-in page asks which account the app is to see, the person says theirs, once. Gives how
 * often they had to.
 */
const arrive = async (p, what, ready) => {
    const mine = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`;
    let said = 0;
    for (const end = Date.now() + 2 * T; ; ) {
        if (await ready().catch(() => false)) return said;
        check(Date.now() < end, `${what} did not come up in ${(2 * T) / 1000} s: the tab is at ${placeSaid(p.page.url())}`);
        if (!said && new URL(p.page.url()).host === `supervisor.${root}` && (await visible(p.page, mine))) {
            await p.page.click(mine);
            said += 1;
        }
        await p.page.waitForTimeout(150);
    }
};
/** Where the tab is: its host and path. */
const placeOf = (p) => {
    const at = new URL(p.page.url());
    return { host: at.host, path: at.pathname };
};

// ------------------------------------------------------------------ the steps, by their names
const STEPS = {
    signedUp: `1. ${A} signs up by passkey and is in Home`,
    before: `2. ${SITE_NAME}, before anything is published: the page "Nothing here yet", naming ${A}`,
    folder: `3. Files in Home: the folder "site" is made and an index.html put in it; the banner says nothing is published and offers Publish`,
    firstPress: `4. THE ONE PRESS: Publish, by somebody who has not opened the Accounts app's page in this load of Home: Home's own window comes up over the page for the Accounts app's question`,
    inTheWindow: `5. Under the bar of that window is the Accounts app's question, by the plugin's own words; the window is closed by its "×", nothing answered: it goes, and Files says the question was not answered`,
    ownWay: `6. THE PERSON'S OWN WAY: "Account settings" shows the request that waits as the one thing on the Accounts app's page; "Allow"; back on Files, Publish: no window and no passkey; the banner says ${SITE_NAME} shows these files, and it does; a browser that is nobody is taken to the sign-in page, which names the address it is opening`,
    changed: `7. the index.html is changed: the banner says ${SITE_NAME} shows what was published before, with the link and Publish; and the address does show that`,
    declined: `8. Publish, Home's window closed by its "×" with nothing answered, and "Don't allow" on the Accounts app's own page: the next press of Publish asks nothing, and the page says in one line that ${A} did not allow it; nothing is published`,
    closed: `9. Publish once more, and Home's window is closed by its "×", nothing answered: the page says the question was not answered and that Publish asks again; nothing is published`,
    always: `10. the request that waits on the Accounts app's page, "${ALWAYS}" ticked, "Allow"; back on Files, Publish: the banner says ${SITE_NAME} shows these files, and it shows the changed one`,
    unasked: `11. the index.html is changed again, and Publish: NOTHING IS ASKED of ${A}; the banner says ${SITE_NAME} shows these files, and it shows the newest`,
    standing: `12. the Accounts app's address typed: its page lists the standing word of step 10 under Services, and "Remove" takes it away`,
    ownAddress: `13. Files at its own address: the index.html is changed; Publish; the page shows the Accounts app's question as one line with "Continue"; "Continue" goes to a page that shows the Accounts app's question, which is left unanswered there. THE PERSON'S OWN WAY: the Accounts app's address typed, the request the one thing there, "${ALWAYS}" ticked, "Allow"; Files' address typed, the banner still offers Publish; pressed again: published`,
    loggedOut: `14. the Accounts app's own sign-in in this browser is ended: the sign-in page asks "Log out of ${ACCOUNTS}.${NETWORK}?", and "Log out" is pressed`,
    notSignedIn: `15. Files at its own address, the Accounts app not signed in as ${A} in this browser and the standing word of step 13: the index.html is changed; Publish; nothing is asked, and the page says in one line that this browser is not signed in to ${ACCOUNTS} as ${A}; nothing is published`,
    signedInAgain: `16. the Accounts app's address is typed and ${A} says it is the account it is to see; back on Files, Publish: published, with no question`,
    underTheBar: `17. THE QUESTION ANSWERED UNDER THE WINDOW'S BAR: the standing word of step 13 is taken away; Files in Home, the index.html is changed, Publish: Home's window comes with the question, and "Allow" is pressed there: the window goes, the banner says ${SITE_NAME} shows these files, and it does, with nothing more pressed`,
    onItsPage: `18. THE QUESTION ANSWERED ON THE PAGE "Continue" GOES TO: Files at its own address, the index.html is changed, Publish, "Continue": the question is on the Accounts app's page for it, the tab's own page; "Allow" is pressed there: the page says "Allowed" and offers "Back to @${FILES}", which leads to Files' first page; the folder "site" is opened, Publish: published, with no question`,
};

// ====================================================================================================== IN HOME
const a = await person("A", true);

await step(a, STEPS.signedUp, async () => {
    await toFirstScreen(a.page);
    const did = await signUp(a, A, { host: `home.${root}` });
    // (The invite's own page, which says the account is made: the person goes on in the window the sign-up ended in.)
    await a.invitePage?.close().catch(() => {});
    // (Wrong expectation: Home entered as nobody.)
    hold(`whose session Home's host has after the sign-up (the tab is at ${placeSaid(a.page.url())})`, (await sessionSub(a, "home")) ?? null, A, null);
    return `did: ${did.join(", ")}`;
});

await step(a, STEPS.before, async () => {
    // (Wrong expectation: a page of the person's own there, which nobody published.)
    hold(`what ${SITE_NAME} shows before anything is published`, await siteShows(a), NOTHING_YET, shows(HEADINGS[0]));
    return `TOLD: on the way to that address the sign-in page asked which account it is to see ${siteAskedSaid()}`;
});

/** Files, wherever its page is: in Home's frame for the steps in Home, the tab itself at its own address later. */
const filesApp = appIn(a.page, FILES, root);
const files = filesApp.asPage();
/** The Accounts app, wherever its page is: on this set in Home's frame, also when its own address is typed. */
const accountsApp = appIn(a.page, ACCOUNTS, root);
const accountsPage = accountsApp.asPage();
/** Files' page is up with the person's own files: it offers "New folder". */
const filesUp = () => files.locator('[data-testid="new-folder"]').isVisible();
/** The standing words the Accounts app's page lists for publishing pages, each by what its "Remove" is called. */
const standing = () => accountsPage.locator('[data-testid="trusted-pages-remove"]').evaluateAll((list) => list.map((one) => one.getAttribute("aria-label")));
/** What follows a press of the Accounts app's page that cannot be pressed, as `accountsShows` writes it. */
const CANNOT = " (cannot be pressed)";
/**
 * WHAT THE ACCOUNTS APP'S PAGE DRAWS, where it is (Accounts ui src/page.ts): a waiting request (its sentence, its
 * one line, the box, the presses: `question`'s shape), what it says of more requests and under the presses, its
 * tabs, and its place. Null: its page is not in the tab.
 */
const accountsShows = async () => {
    const view = accountsApp.view();
    if (!view) return null;
    return view
        .evaluate((cannot) => {
            const said = (node) => (node ? (node.innerText ?? node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
            const one = (id) => document.querySelector(`[data-testid="${id}"]`);
            const sheet = one("request");
            const box = one("request-always");
            return {
                place: location.pathname,
                request: sheet
                    ? {
                          question: said(one("request-question")),
                          does: said(one("request-does")),
                          always: box ? `${said(box.closest("label"))}: ${box.checked ? "ticked" : "not ticked"}` : null,
                          presses: [...sheet.querySelectorAll("button")].map((press) => `${said(press)}${press.disabled ? cannot : ""}`),
                      }
                    : null,
                more: said(one("request-more")),
                note: said(one("request-note")),
                tabs: [...document.querySelectorAll('[data-testid^="tab-"]')].map(said),
            };
        }, CANNOT)
        .catch(() => null);
};
/** Of that reading, what is held: the request and the tabs. */
const accountsSaid = (shown) => (shown ? { request: shown.request, tabs: shown.tabs } : null);
/** The Accounts app's page has drawn a request or its tabs. */
const accountsReady = async () => {
    const shown = await accountsShows();
    return !!shown && (!!shown.request || shown.tabs.length > 0);
};
/**
 * The Accounts app's page ONCE IT SHOWS what the person is there for: a request that can be answered (`wants`
 * "request"), or its tabs and no request ("tabs"). T at the most; the last reading either way, which the hold after
 * it says.
 */
const accountsAt = (wants) => settle(a, accountsShows, (shown) => (wants === "request" ? !!shown.request && shown.request.presses.every((press) => !press.endsWith(CANNOT)) : !shown.request && shown.tabs.length > 0));
/** The dock's menu of the account, and its row "Account settings": pressed once. Gives what the Accounts app's page then shows (`accountsAt`). */
const accountSettings = async (wants) => {
    await a.page.click("#me");
    await a.page.waitForSelector("#panel-me #me-account", { state: "visible", timeout: T });
    await a.page.click("#me-account");
    const there = await settle(a, async () => new URL(a.page.url()).pathname.startsWith(`/@${ACCOUNTS}/`), (yes) => yes);
    check(there === true, `after the dock menu's "Account settings" Home is at ${new URL(a.page.url()).pathname}, which is no place of the Accounts app`);
    return accountsAt(wants);
};
/** A press on the request the Accounts app's page shows ("Allow": `request-allow`; "Don't allow": `request-decline`). Gives what the page shows once the request is gone and its tabs are drawn (`accountsAt`). */
const answer = async (press) => {
    await accountsPage.click(`[data-testid="${press}"]:not([disabled])`, { timeout: T });
    return accountsAt("tabs");
};
/** The box of the request is pressed. Gives the request once the page says the box is ticked (the last reading either way). */
const tickAlways = async () => {
    await accountsPage.click('[data-testid="request-always"]', { timeout: T });
    return (await settle(a, accountsShows, (shown) => shown.request?.always === question(true).always))?.request ?? null;
};
/** Back to Files by the dock's menu of the apps that are open (not by the address: a load of Home forgets what it learned), until its banner offers Publish. Gives where, in words. */
const backToFiles = async () => {
    await a.page.click("#net");
    const open = `#panel-net [data-open="${FILES}"]:visible >> nth=0`;
    await a.page.waitForSelector(open, { state: "visible", timeout: T });
    await a.page.click(open);
    await files.waitForSelector('[data-testid="new-folder"]', { state: "visible", timeout: T });
    const kept = await settle(a, () => visible(files, '[data-testid="site-banner"]'), (yes) => yes, 5000);
    if (!kept) {
        await files.click('[data-testid="file-row"][data-name="site"] button:has-text("site") >> nth=0');
        await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    }
    const offered = await settle(a, () => bannerOf(files), (b) => b.button === "Publish");
    check(offered?.button === "Publish", `back on Files the banner is ${JSON.stringify(offered)}: Publish is not offered`);
    return `${kept ? `the folder "site" was still open` : `Files showed another place, and the folder "site" was opened again`}, at Home's address ${new URL(a.page.url()).pathname}`;
};
/** The page under the bar of Home's window (a frame), while one is shown there; null where none is. */
const underHomesBar = async () => {
    const drawn = await a.page.$("#ask:not([hidden]) #ask-body iframe:not([hidden])");
    return drawn ? drawn.contentFrame() : null;
};
/** Home's window as it stands (`windowOf`'s reading; null: none is up), in words: its bar, and what is under it, where the Accounts app's question is held. */
const windowSaid = (shown, lacks) =>
    !shown
        ? "no window of Home's is up"
        : `Home's window is up ("${shown.who}"; "${shown.why}"), and under its bar ${
              shown.noPage ? `Home says in the question's place ${shown.noPage.says.map((one) => `"${one}"`).join(" ")}, with ${JSON.stringify(shown.noPage.presses)} to press` : `a page is shown that lacks ${lacks.join(", ") || "none of it"}`
          }`;
/**
 * "Publish" in Home, WHERE THE PERSON IS ASKED: Home's window comes up with the Accounts app's page under its bar,
 * and takes a press. Gives what `publish` gave; anything else coming of the press ends the step, saying what came.
 */
const publishToTheWindow = async (when) => {
    const came = await publish(a, files);
    check(came.question, `${when}, "Publish" did not bring Home's window with the Accounts app's page under its bar: ${JSON.stringify({ windowSeen: came.seen, window: came.window ?? null, banner: came.banner })}`);
    return came;
};
/**
 * HOME'S WINDOW IS CLOSED BY ITS DRAWN "×", once it takes a press: nothing is answered. Gives Files' banner once
 * the window is gone and the press of Publish is over (the last reading either way; null: the window stayed up).
 */
const closeWindow = async () => {
    await a.page.waitForFunction(
        () => {
            const ask = document.getElementById("ask");
            return !!ask && !ask.hidden && !ask.classList.contains("hold");
        },
        null,
        { timeout: T },
    );
    await a.page.click("#ask-x");
    windowLeftAt = Date.now();
    return afterAnswer(a, files);
};
/**
 * HOME'S BAR WITH ITS OFFER TO BLOCK AN APP (Home ui arrive.ts `askRuling`, `blockWords`: made where an app's
 * request comes less than 2 s after its one before was put up or ended), as it is at this look: its words, its
 * presses, and what is topmost at the centre of the "×" of Home's window. Null: that bar is not up.
 */
const blockOfferOf = (tab) =>
    tab
        .evaluate(() => {
            const bar = document.getElementById("bar");
            const offer = document.getElementById("block-offer");
            if (!bar || bar.hidden || !offer) return null;
            const said = (node) => (node ? (node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
            const x = document.getElementById("ask-x");
            const box = x?.getBoundingClientRect();
            const top = box && box.width > 0 ? document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2) : null;
            return {
                says: said(offer),
                presses: [...bar.querySelectorAll("button")].map(said),
                topmost: !box || box.width === 0 ? "(the window draws no close)" : !top ? "(nothing)" : bar.contains(top) ? "Home's bar" : top === x || x.contains(top) ? `the "×" itself` : `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}`,
            };
        })
        .catch(() => null);
/** A told line, printed as it is found: a step that cannot go on after it loses nothing told before. */
const tell = (line) => console.log(`     told: ${line}`);
/** The tab as it is at this look: its place, and 300 characters of what it shows. */
const tabNow = async () => ({ place: placeSaid(a.page.url()), text: ((await a.page.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim().slice(0, 300) });
/** The tab once it rests: the same place and the same words at two looks 1 s apart, 20 s at the most. Its place, and 300 characters of what it shows. */
const restOf = async () => {
    let before = "";
    let text = "";
    for (const end = Date.now() + 20000; Date.now() < end; ) {
        await a.page.waitForTimeout(1000);
        text = ((await a.page.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim().slice(0, 300);
        const now = `${placeSaid(a.page.url())} ${text}`;
        if (now === before) break;
        before = now;
    }
    return { place: placeSaid(a.page.url()), text };
};
/** Of the tab's pages (its own, and every frame in it), the least that one of them lacks of the question (`lacksOfQuestion`). */
const lacksInTheTab = async () => {
    let least = [...ALL_OF_IT];
    for (const frame of a.page.frames()) {
        const lacks = await lacksOfQuestion(frame);
        if (lacks.length < least.length) least = lacks;
    }
    return least;
};
/**
 * WHAT THE ACCOUNTS APP'S PAGE FOR ITS QUESTION SAYS IN PLACE OF THE QUESTION, in the tab's own page (Accounts ui
 * src/approve.ts `card`): its title, its words, its one way on, and where that way leads as the page wrote it.
 * Null: the tab's own page draws no such card (the question is still there, or it is another page).
 */
const cardOf = (tab) =>
    tab
        .evaluate(() => {
            const one = (id) => document.querySelector(`[data-testid="${id}"]`);
            const said = (node) => (node ? (node.textContent ?? "").replace(/\s+/g, " ").trim() : null);
            if (!one("approve-state")) return null;
            return { title: said(one("approve-title")), words: said(one("approve-words")), way: said(one("approve-way")), leadsTo: one("approve-way")?.getAttribute("href") ?? null };
        })
        .catch(() => null);

await step(a, STEPS.folder, async () => {
    await files.goto(`${HOME}/@${FILES}/`);
    await filesApp.shown();
    await files.waitForSelector('[data-testid="new-folder"]', { state: "visible", timeout: T });
    check(filesApp.where() === "home", `Files' page is not in Home's frame: the tab is at ${placeSaid(a.page.url())}`);
    await files.click('[data-testid="new-folder"]');
    await files.fill('[data-testid="name-field"]', "site");
    await files.press('[data-testid="name-field"]', "Enter");
    await files.waitForSelector('[data-testid="file-row"][data-name="site"]', { state: "visible", timeout: T });
    await files.click('[data-testid="file-row"][data-name="site"] button:has-text("site") >> nth=0');
    await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    const said = await putIndex(a, files, HEADINGS[0]);
    await files.waitForSelector('[data-testid="file-row"][data-name="index.html"]', { state: "visible", timeout: T });
    // (Wrong expectation: the folder still empty.)
    hold(`the files listed in the folder "site" after the upload`, await rowsOf(files), ["index.html"], []);
    const now = await settle(a, () => bannerOf(files), (b) => b.state === "none" && b.button === "Publish");
    // (Wrong expectation: the banner of a folder the address shows already, with its link and no button.)
    hold(`the banner of "site" before anything is published`, now, banner("none"), banner("same"));
    await snap(a, "site-not-published");
    return `the upload's dialog said: "${said.slice(0, 160)}"; Home's address of the place: ${new URL(a.page.url()).pathname}`;
});

await step(a, STEPS.firstPress, async () => {
    const first = await publish(a, files);
    // (Read only where the window did not come with its page: what Home's bar says then, for the line's own words.)
    const bar = first.question ? null : await barAtRest(a);
    // HELD (it was the walk's open check for gofractally/psibase#3417, which is mended).
    // (Wrong expectation: no window. Home's bar says that accounts "is not one of your apps, so it was not asked and
    // nothing was done", with "OK" to press, and Files says under its banner that the question was not answered: what
    // a person saw at a first press before that issue was mended.)
    hold(
        `whether one press of "Publish" in Home, by somebody who has not opened the Accounts app's page in this load of Home, brought Home's window up over the page, with the Accounts app's page under its bar, taking a press (${
            first.question
                ? "it did"
                : `${first.window ? "Home's window came with Home's own words in the page's place" : first.seen ? "Home's window was up, and is not" : "no window of Home's came"}; Home's bar says "${bar?.says ?? "(no bar is up)"}", with ${JSON.stringify(bar?.presses ?? [])} to press; Files says under its banner "${underBanner(first.banner)}"`
        })`,
        first.question,
        true,
        false,
    );
    return `TOLD: while Home's window is up Files' button reads "${first.banner?.button ?? "(no button)"}"`;
});

await step(a, STEPS.inTheWindow, async () => {
    // THE WINDOW THE ONE PRESS OF STEP 4 BROUGHT, as it stands: nothing was pressed since. The page under its bar says
    // "One moment" until the plugin has told it the request (Accounts ui src/approve.ts): the question is looked for
    // until it is there whole, 30 s at the most; the last reading either way, which the hold says.
    const lacks = (await settle(a, async () => lacksOfQuestion(await underHomesBar()), (least) => least.length === 0)) ?? [...ALL_OF_IT];
    const shown = await windowOf(a.page);
    await snap(a, "home-window", { fullPage: false });
    // HELD (it was the walk's open check for gofractally/psibase#3419, which is mended).
    // (Wrong expectation: none of the question is there. Under the window's bar Home says in its place "@accounts
    // could not show its question here.", with the one press "Back to @ipfs": what a person saw before that issue was
    // mended, the Accounts app having no page for its question.)
    hold(`what the page under the bar of Home's window lacks of the Accounts app's question (${ASKS_IN_WORDS}), after the one press of "Publish" in Home (${windowSaid(shown, lacks)})`, lacks, [], ALL_OF_IT);
    // THE WINDOW'S DRAWN CLOSE, nothing answered, and what Files says then.
    const now = await closeWindow();
    // (Wrong expectation: published, with nothing answered.)
    hold(`the banner after the window of the first press was closed by its "×", nothing answered`, now, banner("none", { asked: NOT_ANSWERED }), banner("same"));
    // (Wrong expectation: Home's window left up over the page.)
    hold(`Home's window after its "×"`, (await askShown(a.page)) ? "still up" : "gone", "gone", "still up");
});

await step(a, STEPS.ownWay, async () => {
    const waits = await accountSettings("request");
    // (Wrong expectation: no request on the page: its tabs, as for somebody nothing is asked of.)
    hold(`what the Accounts app's page shows after "Account settings", the question not answered in Home's window`, accountsSaid(waits), WAITS, NOTHING_WAITS);
    // (Wrong expectation: the reading finds none of it. This is the reading steps 5 and 13 hold the question by: here it is held to find the question on the Accounts app's own page too.)
    hold(`what the reading of the question by the plugin's words alone lacks, of the request on the Accounts app's own page`, await lacksOfQuestion(accountsApp.view()), [], ALL_OF_IT);
    const after = await answer("request-allow");
    // (Wrong expectation: the request still waiting after the press.)
    hold(`what the Accounts app's page shows after "Allow"`, accountsSaid(after), NOTHING_WAITS, WAITS);
    const back = await backToFiles();
    const came = await publish(a, files);
    // (Wrong expectation: asked once more, by Home's window.)
    hold(`what the press of Publish after "Allow" brought over the page`, { question: came.question, windowSeen: came.seen }, { question: false, windowSeen: false }, { question: false, windowSeen: true });
    // (Wrong expectation: nothing published by that press.)
    hold(`the banner after the press of Publish that followed "Allow", nothing more pressed`, came.banner, banner("same"), banner("none", { asked: NOT_ANSWERED }));
    const passkey = prompts(a);
    // (Wrong expectation: the passkey asked for once, which nobody pressed for.)
    hold(`the passkey from "Account settings" to the banner's "Published": how often asked for, how often made`, { get: passkey.get, create: passkey.create }, { get: 0, create: 0 }, { get: 1, create: 0 });
    // (Wrong expectation: the address still with no pages.)
    hold(`what ${SITE_NAME} shows to ${A} after the publish`, await siteShows(a), shows(HEADINGS[0]), NOTHING_YET);
    await snap(a, "published");
    const nobody = await nobodyGets();
    // (Wrong expectation: the pages served to a browser that is nobody, at the address itself.)
    hold(
        `where a browser that is nobody (a browser of its own, with no account) rests, given ${SITE_NAME}, and what the sign-in page says it is opening`,
        nobody.held,
        { rests: "supervisor/sign-in.html", screen: "view-welcome", opening: `You're opening ${SITE_NAME}` },
        { rests: `${A}/`, screen: null, opening: null },
    );
    return `TOLD: back to Files: ${back}. TOLD of the browser that is nobody: ${nobody.told}`;
});

await step(a, STEPS.changed, async () => {
    const now = await changed(a, files, HEADINGS[1]);
    // (Wrong expectation: the banner still saying the address shows these files.)
    hold(`the banner with the file changed after a publish`, now, banner("differs"), banner("same"));
    // (Wrong expectation: the changed file shown at the address, which nobody published.)
    hold(`what ${SITE_NAME} shows with the file changed and not published`, await siteShows(a), shows(HEADINGS[0]), shows(HEADINGS[1]));
});

await step(a, STEPS.declined, async () => {
    await publishToTheWindow("with the file changed");
    const left = await closeWindow();
    check(left?.asked === NOT_ANSWERED, `after Home's window was closed by its "×" the banner is ${JSON.stringify(left)}: Files does not say the question was not answered`);
    const waits = await accountSettings("request");
    // (Wrong expectation: no box to tick: asked every time.)
    hold(`what the Accounts app's page shows after "Account settings", asked again`, accountsSaid(waits), WAITS, { request: { ...question(false), always: null }, tabs: [] });
    const after = await answer("request-decline");
    // (Wrong expectation: the request still waiting after the press.)
    hold(`what the Accounts app's page shows after "Don't allow"`, accountsSaid(after), NOTHING_WAITS, WAITS);
    const back = await backToFiles();
    const came = await publish(a, files);
    // (Wrong expectation: asked once more by Home's window, the answer kept nowhere.)
    hold(`what the press of Publish after "Don't allow" came to: whether Home's window was up, and the banner`, { windowSeen: came.seen, banner: came.banner }, { windowSeen: false, banner: banner("differs", { refused: DECLINED }) }, { windowSeen: true, banner: banner("differs", { asked: NOT_ANSWERED }) });
    // (Wrong expectation: published all the same.)
    hold(`what ${SITE_NAME} shows after "Don't allow"`, await siteShows(a), shows(HEADINGS[0]), shows(HEADINGS[1]));
    await snap(a, "not-allowed");
    return `TOLD: back to Files: ${back}`;
});

await step(a, STEPS.closed, async () => {
    await publishToTheWindow(`after "Don't allow" was said by one press of Publish`);
    // (Wrong expectation: a close that says it refuses.)
    hold(`the close of Home's window over the page: what is drawn, and what it is called`, (await windowOf(a.page))?.close ?? null, { drawn: "×", called: "Close: nothing is decided" }, { drawn: "×", called: "Don't allow" });
    await snap(a, "home-window-again", { fullPage: false });
    // HOME'S BAR WITH THE BLOCK OFFER, where it is up: it lies over the window's head (issue 3421), so the person
    // answers it first, "Not now". TOLD, and held by nothing: whether it is up goes by the 2 s of Home's rule.
    const since = windowLeftAt === null || pressedAt === null ? "an unknown number of" : pressedAt - windowLeftAt;
    const offer = await blockOfferOf(a.page);
    if (offer) {
        tell(`issue 3421: over Home's window lies Home's bar with its block offer, which says "${offer.says}", with ${JSON.stringify(offer.presses)} to press; topmost at the centre of the window's "×": ${offer.topmost}; this press of Publish came ${since} ms after the window before was closed (the walk's own clock)`);
        await a.page.click('#bar:not([hidden]) [data-do="block-no"]');
        const gone = await settle(a, async () => (await blockOfferOf(a.page)) === null, (yes) => yes, 5000);
        check(gone === true, `5 s after "Not now" Home's bar with the block offer is still up: ${JSON.stringify(await blockOfferOf(a.page))}`);
        tell(`"Not now", pressed: the bar is gone; the window's "×" is pressed next`);
    } else tell(`no bar of Home's with a block offer is up over the window; this press of Publish came ${since} ms after the window before was closed (the walk's own clock); the "×" is pressed at once`);
    const now = await closeWindow();
    // (Wrong expectation: the close taken for "Don't allow".)
    hold(`the banner after Home's window was closed by its "×", nothing answered`, now, banner("differs", { asked: NOT_ANSWERED }), banner("differs", { refused: DECLINED }));
    // (Wrong expectation: published all the same.)
    hold(`what ${SITE_NAME} shows after the window was closed, nothing answered`, await siteShows(a), shows(HEADINGS[0]), shows(HEADINGS[1]));
    await snap(a, "not-answered");
});

await step(a, STEPS.always, async () => {
    const waits = await accountSettings("request");
    // (Wrong expectation: nothing waits: the close took the request away.)
    hold(`what the Accounts app's page shows after "Account settings", the window closed with nothing answered`, accountsSaid(waits), WAITS, NOTHING_WAITS);
    // (Wrong expectation: the box not ticked by the press.)
    hold(`the request with its box pressed`, await tickAlways(), question(true), question(false));
    const after = await answer("request-allow");
    // (Wrong expectation: the request still waiting, ticked, after the press.)
    hold(`what the Accounts app's page shows after "Allow", the box ticked`, accountsSaid(after), NOTHING_WAITS, { request: question(true), tabs: [] });
    const back = await backToFiles();
    const came = await publish(a, files);
    // (Wrong expectation: still not published as it is now.)
    hold(`the banner after the press of Publish that followed "Always trust" and "Allow"`, came.banner, banner("same"), banner("differs"));
    // (Wrong expectation: the address still with what was published before.)
    hold(`what ${SITE_NAME} shows after "Always trust", "Allow" and Publish`, await siteShows(a), shows(HEADINGS[1]), shows(HEADINGS[0]));
    return `TOLD: back to Files: ${back}`;
});

await step(a, STEPS.unasked, async () => {
    await changed(a, files, HEADINGS[2]);
    const came = await publish(a, files);
    // (Wrong expectation: asked again by Home's window, the standing word kept nowhere.)
    hold(`what the press of Publish brought over the page, with the standing word`, { question: came.question, windowSeen: came.seen }, { question: false, windowSeen: false }, { question: false, windowSeen: true });
    // (Wrong expectation: not published, a question waiting.)
    hold(`the banner after a Publish that asked nothing`, came.banner, banner("same"), banner("differs", { asked: NOT_ANSWERED }));
    // (Wrong expectation: the address still with what was published before.)
    hold(`what ${SITE_NAME} shows after a Publish that asked nothing`, await siteShows(a), shows(HEADINGS[2]), shows(HEADINGS[1]));
});

await step(a, STEPS.standing, async () => {
    await accountsPage.goto(ACCOUNTS_ADDRESS);
    const said = await arrive(a, "the Accounts app's page", accountsReady);
    const at = { where: accountsApp.where(), ...placeOf(a) };
    await accountsPage.click('[data-testid="tab-services"]', { timeout: T });
    const listed = await settle(a, standing, (list) => list.length > 0);
    // (Wrong expectation: nothing listed: the box ticked in step 10 kept nothing a person can see or take back.)
    hold(`the standing words the Accounts app's page lists for publishing pages`, listed, [STANDING], []);
    const before = prompts(a).get;
    await accountsPage.click('[data-testid="trusted-pages-remove"]', { timeout: T });
    const after = await settle(a, standing, (list) => list.length === 0);
    const note = await accountsPage.locator('[data-testid="trusted-pages-note"]').allInnerTexts().catch(() => []);
    // (Wrong expectation: the word still standing after "Remove".)
    hold(`the standing words listed after "Remove" (what the page says under that list: ${JSON.stringify(note)})`, after, [], [STANDING]);
    return `TOLD: the Accounts app's address, typed, came up ${at.where === "home" ? `in Home's frame, at Home's address ${at.path}` : `as ${JSON.stringify(at)}`}; the sign-in page asked which account it is to see ${said} time(s); for "Remove" the passkey was asked for ${prompts(a).get - before} time(s)`;
});

// ====================================================================================== AT THE PAGE'S OWN ADDRESS
await step(a, STEPS.ownAddress, async () => {
    await files.goto(SITE_FOLDER);
    const said = await arrive(a, "Files' page at its own address", filesUp);
    await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    // (Wrong expectation: Files' page in Home's frame, where the dock asks on the spot.)
    hold(`where Files' page is, its own address typed`, { where: filesApp.where(), ...placeOf(a) }, { where: "tab", host: `${FILES}.${root}`, path: `/@${A}/site/` }, { where: "home", host: `home.${root}`, path: `/@${FILES}/@${A}/site/` });
    await changed(a, files, HEADINGS[3]);
    const came = await publish(a, files);
    // (Wrong expectation: the words of the dock, where the question was put on the spot and left unanswered.)
    hold(`the banner after Publish at the page's own address`, came.banner, banner("differs", { asked: SENTENCE, goesOn: "Continue" }), banner("differs", { asked: NOT_ANSWERED }));
    await snap(a, "question-at-own-address");
    // "CONTINUE", and where the tab comes to rest: the Accounts app's question is held there.
    a.visited.length = 0;
    await files.click('[data-testid="publish-continue"]');
    const left = await settle(a, async () => new URL(a.page.url()).host !== `${FILES}.${root}`, (yes) => yes);
    check(left === true, `${T / 1000} s after "Continue" the tab is still at ${placeSaid(a.page.url())}`);
    let rest = await restOf();
    // (Where the sign-in page asks on the way which account the Accounts app is to see, the person says theirs.)
    const mine = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`;
    const again = (await visible(a.page, mine)) ? 1 : 0;
    if (again) {
        await a.page.click(mine);
        rest = await restOf();
    }
    const road = roadOf(a.visited);
    // The page the tab rests at says "One moment" until the plugin has told it the request (Accounts ui
    // src/approve.ts): the question is looked for until the tab shows it whole, 30 s at the most; the last reading
    // either way, with the place and the words of that moment.
    const lacks = (await settle(a, lacksInTheTab, (least) => least.length === 0)) ?? [...ALL_OF_IT];
    const stands = await tabNow();
    // HELD (it was the walk's open check for gofractally/psibase#3419, which is mended).
    // (Wrong expectation: none of the question is there. The tab rests at a page that says "Not found": what a person
    // saw before that issue was mended, the Accounts app having no page for its question.)
    hold(`what the tab lacks of the Accounts app's question (${ASKS_IN_WORDS}) after "Continue" under Files' banner at its own address (it came to rest at ${rest.place} and is at ${stands.place}, where the page says "${stands.text}")`, lacks, [], ALL_OF_IT);
    // (THE QUESTION IS LEFT UNANSWERED ON THAT PAGE: the walk's head, "NOT WALKED HERE".)
    // THE PERSON'S OWN WAY: the Accounts app's address typed.
    await accountsPage.goto(ACCOUNTS_ADDRESS);
    const asked = await arrive(a, "the Accounts app's page", accountsReady);
    const at = { where: accountsApp.where(), ...placeOf(a) };
    const waits = await accountsAt("request");
    // (Wrong expectation: nothing waits there: the question gone with the page that showed it, when the tab left it.)
    hold(`what the Accounts app's page shows, its address typed after "Continue"`, accountsSaid(waits), WAITS, NOTHING_WAITS);
    // (Wrong expectation: the box not ticked by the press.)
    hold(`the request with its box pressed, the Accounts app's address typed`, await tickAlways(), question(true), question(false));
    const after = await answer("request-allow");
    // (Wrong expectation: the request still waiting, ticked, after the press.)
    hold(`what the Accounts app's page shows after "Allow", its address typed`, accountsSaid(after), NOTHING_WAITS, { request: question(true), tabs: [] });
    const stays = placeSaid(a.page.url());
    await files.goto(SITE_FOLDER);
    await arrive(a, "Files' page at its own address", filesUp);
    const returned = await settle(a, () => bannerOf(files), (b) => b.button === "Publish");
    // (Wrong expectation: published by the answer alone, with no second press.)
    hold(`the banner back on Files after "Allow" on the Accounts app's page`, returned, banner("differs"), banner("same"));
    const second = await publish(a, files);
    // (Wrong expectation: asked once more.)
    hold(`the banner after the second press of Publish`, second.banner, banner("same"), banner("differs", { asked: SENTENCE, goesOn: "Continue" }));
    // (Wrong expectation: the address still with what was published before.)
    hold(`what ${SITE_NAME} shows after the second press`, await siteShows(a), shows(HEADINGS[3]), shows(HEADINGS[2]));
    return `TOLD: the sign-in page asked which account Files is to see ${said} time(s); "Continue" took the tab by ${road || "(nothing recorded)"}, and on that way the sign-in page asked which account the Accounts app is to see ${again} time(s); the Accounts app's address, typed, came up ${at.where === "home" ? `in Home's frame, at Home's address ${at.path}` : `as ${JSON.stringify(at)}`} (asked which account: ${asked} time(s)); after "Allow" the tab stayed at ${stays}`;
});

await step(a, STEPS.loggedOut, async () => {
    await a.page.goto(`${SIGN_IN}?${new URLSearchParams({ app: ACCOUNTS, path: "/", intent: "guest" })}`);
    await a.page.waitForSelector("#view-leave:not([hidden]) #leave-go", { state: "visible", timeout: T });
    const asked = await a.page.evaluate(() => ({ title: document.getElementById("leave-title").textContent.trim(), presses: [...document.querySelectorAll("#view-leave button")].filter((b) => b.getClientRects().length > 0).map((b) => b.textContent.trim()) }));
    // (Wrong expectation: the page asking about another app.)
    hold(`what the sign-in page asks`, asked, { title: `Log out of ${ACCOUNTS}.${NETWORK}?`, presses: ["Log out", "Stay signed in"] }, { title: `Log out of ${FILES}.${NETWORK}?`, presses: ["Log out", "Stay signed in"] });
    const detail = (await a.page.locator("#leave-detail").innerText()).replace(/\s+/g, " ").trim();
    await a.page.click("#leave-go");
    const sessions = await settle(a, async () => ({ [ACCOUNTS]: (await sessionSub(a, ACCOUNTS)) ?? null, [FILES]: (await sessionSub(a, FILES)) ?? null }), (s) => s[ACCOUNTS] === null);
    // (Wrong expectation: the Accounts app's host still with the person's session.)
    hold(`whose session each host has after "Log out"`, sessions, { [ACCOUNTS]: null, [FILES]: A }, { [ACCOUNTS]: A, [FILES]: A });
    return `TOLD: the page said under its question: "${detail}"; after "Log out" the tab is at ${placeSaid(a.page.url())}`;
});

await step(a, STEPS.notSignedIn, async () => {
    await files.goto(SITE_FOLDER);
    await arrive(a, "Files' page at its own address", filesUp);
    await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    await changed(a, files, HEADINGS[4]);
    const came = await publish(a, files);
    // (Wrong expectation: published, by an app nobody is signed in to.)
    hold(`the banner after Publish with the Accounts app not signed in`, came.banner, banner("differs", { refused: NOT_SIGNED_IN }), banner("same"));
    // (Wrong expectation: published all the same.)
    hold(`what ${SITE_NAME} shows after that Publish`, await siteShows(a), shows(HEADINGS[3]), shows(HEADINGS[4]));
    await snap(a, "accounts-not-signed-in");
});

await step(a, STEPS.signedInAgain, async () => {
    await accountsPage.goto(ACCOUNTS_ADDRESS);
    const said = await arrive(a, "the Accounts app's page", accountsReady);
    // (Wrong expectation: the Accounts app's host with nobody's session still.)
    hold(`whose session the Accounts app's host has, its address typed and the account said`, (await sessionSub(a, ACCOUNTS)) ?? null, A, null);
    await files.goto(SITE_FOLDER);
    await arrive(a, "Files' page at its own address", filesUp);
    const before = await settle(a, () => bannerOf(files), (b) => b.state === "differs" && b.button === "Publish");
    check(before?.state === "differs" && before.button === "Publish", `back on Files the banner is ${JSON.stringify(before)}: Publish is not offered`);
    const came = await publish(a, files);
    // (Wrong expectation: refused once more.)
    hold(`the banner after Publish with the Accounts app signed in again`, came.banner, banner("same"), banner("differs", { refused: NOT_SIGNED_IN }));
    // (Wrong expectation: the address still with what was published before.)
    hold(`what ${SITE_NAME} shows at the walk's end`, await siteShows(a), shows(HEADINGS[4]), shows(HEADINGS[3]));
    return `TOLD: the sign-in page asked which account the Accounts app is to see ${said} time(s)`;
});

// ============================================================ THE QUESTION ANSWERED WHERE IT IS FIRST SHOWN
// The Accounts app's page for its question (Accounts ui approve.html, src/approve.ts) is the sheet of the Accounts
// app's own page, for the one request. In the two steps below "Allow" is pressed ON THAT PAGE: under the bar of
// Home's window, and at the top of the tab where "Continue" took it. The box is left as it is, so nothing stands
// after either answer.
await step(a, STEPS.underTheBar, async () => {
    // THE STANDING WORD OF STEP 13 IS TAKEN AWAY FIRST, as step 12 holds it of step 10's: with it standing nothing is asked.
    await accountsPage.goto(ACCOUNTS_ADDRESS);
    await arrive(a, "the Accounts app's page", accountsReady);
    await accountsPage.click('[data-testid="tab-services"]', { timeout: T });
    const listed = await settle(a, standing, (list) => list.length > 0);
    check(listed?.length === 1 && listed[0] === STANDING, `the Accounts app's page lists ${JSON.stringify(listed)} as the standing words for publishing pages, where step 13 left one`);
    await accountsPage.click('[data-testid="trusted-pages-remove"]', { timeout: T });
    const kept = await settle(a, standing, (list) => list.length === 0);
    check(kept?.length === 0, `after "Remove" the Accounts app's page still lists ${JSON.stringify(kept)}`);
    // FILES IN HOME, by Home's address of it, typed: a load of Home in which nobody has opened the Accounts app's page.
    await files.goto(`${HOME}/@${FILES}/`);
    await filesApp.shown();
    await files.waitForSelector('[data-testid="new-folder"]', { state: "visible", timeout: T });
    check(filesApp.where() === "home", `Files' page is not in Home's frame: the tab is at ${placeSaid(a.page.url())}`);
    await files.click('[data-testid="file-row"][data-name="site"] button:has-text("site") >> nth=0');
    await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    await changed(a, files, HEADINGS[5]);
    await publishToTheWindow("with the standing word taken away and the file changed");
    // (The page under the bar says "One moment" until the plugin has told it the request: step 5.)
    const lacks = (await settle(a, async () => lacksOfQuestion(await underHomesBar()), (least) => least.length === 0)) ?? [...ALL_OF_IT];
    const under = await underHomesBar();
    check(!!under && lacks.length === 0, `the page under the bar of Home's window lacks ${lacks.join(", ")} of the Accounts app's question, so there is no "Allow" to press (${windowSaid(await windowOf(a.page), lacks)})`);
    await snap(a, "home-window-to-allow", { fullPage: false });
    const before = prompts(a).get;
    // THE ONE PRESS: "Allow", on the page under the window's bar.
    await under.click('[data-testid="request-allow"]:not([disabled])', { timeout: T });
    const now = await afterAnswer(a, files);
    // (Wrong expectation: the window left up over the page.)
    hold(`Home's window after the one press of "Allow" under its bar`, (await askShown(a.page)) ? "still up" : "gone", "gone", "still up");
    // (Wrong expectation: the answer taken and nothing published by it: Publish to be pressed once more.)
    hold(`the banner once Home's window is gone, "Allow" pressed under its bar and nothing more pressed`, now, banner("same"), banner("differs"));
    // (Wrong expectation: the address still with what was published before.)
    hold(`what ${SITE_NAME} shows after "Allow" under the bar of Home's window`, await siteShows(a), shows(HEADINGS[5]), shows(HEADINGS[4]));
    await snap(a, "allowed-under-the-bar");
    return `TOLD: between the press of "Allow" and the banner's "Published" the passkey was asked for ${prompts(a).get - before} time(s)`;
});

await step(a, STEPS.onItsPage, async () => {
    await files.goto(SITE_FOLDER);
    const said = await arrive(a, "Files' page at its own address", filesUp);
    await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    await changed(a, files, HEADINGS[6]);
    const came = await publish(a, files);
    check(came.banner?.asked === SENTENCE && came.banner.goesOn === "Continue", `after Publish at Files' own address the banner is ${JSON.stringify(came.banner)}: it does not show the question with "Continue"`);
    a.visited.length = 0;
    await files.click('[data-testid="publish-continue"]');
    const left = await settle(a, async () => new URL(a.page.url()).host !== `${FILES}.${root}`, (yes) => yes);
    check(left === true, `${T / 1000} s after "Continue" the tab is still at ${placeSaid(a.page.url())}`);
    await restOf();
    // (Where the sign-in page asks on the way which account the Accounts app is to see, the person says theirs.)
    const mine = `#view-account:not([hidden]) #acct-list button:has-text("Continue as ${A}")`;
    const again = (await visible(a.page, mine)) ? 1 : 0;
    if (again) {
        await a.page.click(mine);
        await restOf();
    }
    const road = roadOf(a.visited);
    // (The page says "One moment" until the plugin has told it the request: step 13.)
    const lacks = (await settle(a, lacksInTheTab, (least) => least.length === 0)) ?? [...ALL_OF_IT];
    const stands = await tabNow();
    check(lacks.length === 0, `after "Continue" the tab lacks ${lacks.join(", ")} of the Accounts app's question, so there is no "Allow" to press (it is at ${stands.place}, where the page says "${stands.text}")`);
    // HELD: the question is on the Accounts app's page for it, and that page is the tab's own (Accounts ui
    // src/approve-main.ts: the one page of that app that stays at its own address).
    // (Wrong expectation: the tab handed to Home, as the Accounts app's own page hands it, the question in Home's frame.)
    hold(
        `where the Accounts app's question is after "Continue" under Files' banner at its own address`,
        { ...placeOf(a), question: (await a.page.locator('[data-testid="request"]').count()) > 0 ? "on the tab's own page" : "in a frame of the tab" },
        { host: `${ACCOUNTS}.${root}`, path: "/approve.html", question: "on the tab's own page" },
        { host: `home.${root}`, path: `/@${ACCOUNTS}/approve.html`, question: "in a frame of the tab" },
    );
    await snap(a, "question-on-its-own-page");
    const before = prompts(a).get;
    // THE ONE PRESS: "Allow", on that page.
    await a.page.click('[data-testid="request-allow"]:not([disabled])', { timeout: T });
    const card = await settle(a, () => cardOf(a.page), (drawn) => drawn.title !== "One moment");
    const passkey = prompts(a).get - before;
    // HELD as that page's unit tests have it (Accounts ui src/approve.test.ts, "on a page of its own"): "Allowed",
    // one line that sends the person back to the app that asked, and the one way on, to that app's own first page.
    // (Wrong expectation: the page of the other answer, "Not allowed", which has the way back alone.)
    hold(
        `what the Accounts app's page for its question says after "Allow", at the top of the tab: its title, its words, its one way on, and where that leads`,
        card ?? "the page draws no card in the question's place",
        { title: "Allowed", words: `Go back to @${FILES} and try again.`, way: `Back to @${FILES}`, leadsTo: `${S}://${FILES}.${root}/` },
        { title: "Not allowed", words: null, way: `Back to @${FILES}`, leadsTo: `${S}://${FILES}.${root}/` },
    );
    await snap(a, "allowed-on-its-own-page");
    // THE WAY ON, pressed: Files' first page, which shows somebody who is signed in their own files (Ipfs ui
    // src/hooks/use-files.ts: "`/`, signed in: your own files").
    await a.page.click('[data-testid="approve-way"]', { timeout: T });
    const asked = await arrive(a, "Files' first page", filesUp);
    const back = await settle(a, async () => ({ where: filesApp.where(), ...placeOf(a) }), (at) => at.path !== "/");
    // (Wrong expectation: the folder the question was asked from. The hop that brought the person carried no place to go back to.)
    hold(`where "Back to @${FILES}" took the tab, once Files' page is up`, back, { where: "tab", host: `${FILES}.${root}`, path: `/@${A}/` }, { where: "tab", host: `${FILES}.${root}`, path: `/@${A}/site/` });
    // "TRY AGAIN", as that page said: the folder is opened, and Publish.
    await files.click('[data-testid="file-row"][data-name="site"] button:has-text("site") >> nth=0');
    await files.waitForSelector('[data-testid="site-banner"]', { state: "visible", timeout: T });
    const offered = await settle(a, () => bannerOf(files), (b) => b.state === "differs" && b.button === "Publish");
    check(offered?.state === "differs" && offered.button === "Publish", `back in the folder "site" the banner is ${JSON.stringify(offered)}: Publish is not offered`);
    const second = await publish(a, files);
    // (Wrong expectation: asked once more, the answer given on that page kept nowhere.)
    hold(`the banner after Publish, pressed after "Allow" on the Accounts app's page for its question`, second.banner, banner("same"), banner("differs", { asked: SENTENCE, goesOn: "Continue" }));
    // (Wrong expectation: the address still with what was published before.)
    hold(`what ${SITE_NAME} shows after the Publish that followed "Allow" on that page`, await siteShows(a), shows(HEADINGS[6]), shows(HEADINGS[5]));
    return `TOLD: the sign-in page asked which account Files is to see ${said} time(s); "Continue" took the tab by ${road || "(nothing recorded)"}, and on that way the sign-in page asked which account the Accounts app is to see ${again} time(s); for "Allow" on that page the passkey was asked for ${passkey} time(s); on the way back the sign-in page asked which account Files is to see ${asked} time(s)`;
});

// ------------------------------------------------------------------ the end
const count = lines.holdsEnd();
const wrong = lines.wrongEnd();
await done(`TOLD: on the way to ${SITE_NAME}, opened in a new tab each time it was read, the sign-in page asked which account that address is to see ${siteAskedSaid()}.${count.line}${wrong.lines}`);
if (!count.well || !wrong.well) process.exit(1);
