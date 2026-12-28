// "SIGN-IN & SECURITY", WALKED ON A STAND-IN FOR THE NETWORK: what the tab draws of what the key service's plugin
// answers, and above all of what it REFUSES. No chain, no node, no server, no port.
//
//     node security-mock.mjs [the site's folder]
//
//     PLAYWRIGHT_CORE   a folder that holds node_modules/playwright-core (nothing is installed or downloaded)
//     CHROME            the browser's program, where it is not Playwright's own under the home's cache
//     PLANT             one planted fault of the list below: the walk passes only with none planted.
//                       PLANT=every: each plant in turn, in this one run and this one browser; that run passes
//                       only if EVERY plant turns red EXACTLY the steps named for it (a step not named that is
//                       red, or a named one that stays green, fails it)
//
// THE PAGE IS THE SITE'S OWN FILES, AS THEY ARE (../site: index.html, main.js, hooks.js, page-config.js,
// security-data.js, the style sheets), loaded in a headless browser under an origin that is nowhere
// (auth-sig.mock.invalid). EVERY request of the page is answered by this script, from that folder, under the
// site's own content policy (`_csp`). ONE module is not the site's and is stood in for: the network's shared
// library, `/common/common-lib.js`. The stand-in says who is signed in (`account`) and answers a call of the key
// service's plugin (`getSupervisor().functionCall`) from the table of the step, an answer or a refusal in words;
// a call the table has no line for is refused as such, and is a fault of the step. Anything else the page asks
// for, of this origin or of any other, is a fault too. The stand-in also keeps who asked to hear whether the page
// is shown (`dock.onVisibility`), and the walk tells them (`__shown`), as the library does when that changes.
//
// WHAT IS HELD is what a person is shown, by the page's own marks (`data-card`, `data-unread`, `data-do`) and its
// own sentences, written HERE and not read from the page's files; and WHEN THE PAGE ASKS THE NODE: every call of
// the plugin is written down, so "nothing was asked" and "it asked again" are counted, never waited for. Where
// time must pass, it is the page's own clock that is run forward (the browser library's `page.clock`): the walk
// sleeps nowhere.
//
// WHAT THIS CANNOT SHOW: the plugin, the supervisor, the chain (the stand-in answers in their place: the walk on a
// chain is account-page.mjs); the library's own answer to "shown or not" (the dock's word, the document's); a
// finger; Safari.
//
// PLANTED FAULTS (each ONE change of a file of the site, made by this script in what it serves and nowhere else;
// a plant whose place is not in the file exactly once stops the run). What each is, in words; the steps each must
// turn red are in the table `PLANTS` below, by the steps' names, and PLANT=every holds each plant to them:
//   accounts-take-the-tab   main.js: a failure of "whose partner" is thrown on, as before the lists were read apart
//   requests-take-the-tab   main.js: a failure of "what waits" is thrown on
//   not-asked-is-none       security-data.js: recovery requests that did not come are read as none
//   reason-on-the-screen    main.js: the reason is said on the card, outside Details
//   again-reads-nothing     main.js: "Try again" reads nothing
//   record-says-nothing     main.js: a failure of the record is not said
//   nothing-waits-unsaid    main.js: where what waits was read as nothing, the card still says "shown below"
//   nobody-gets-a-card      main.js: a person who is nobody's partner is shown the section for a list that failed
//   unasked-reread-redraws  main.js: a re-read nobody asked for draws its failure over what was drawn
//   timer-back              main.js: the page reads again by itself every 10 s
//   dock-shown-unheard      main.js: the page does not hear that it is shown again
//   back-reads              main.js: the page reads when it is told that it went to the back
//   focus-unheard           main.js: the page does not read again when its window is focused
//   pageshow-unheard        main.js: the page does not read again when it is shown from the browser's cache
//   reread-draws-nothing    main.js: a re-read nobody asked for draws nothing, whatever it read
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const site = path.resolve(process.argv[2] ?? path.join(here, "..", "site"));
if (!process.env.PLAYWRIGHT_CORE || !fs.existsSync(path.join(site, "main.js"))) {
    console.error("usage: PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> node security-mock.mjs [the site's folder]");
    process.exit(2);
}
const { chromium } = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "package.json"))("playwright-core");
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

const ROOT = "mock.invalid";
const ORIGIN = `https://auth-sig.${ROOT}`;
const T = 15000;

// The steps, by the names the plants are held to.
const ALL_READ = "ALL READ";
const BOTH_REFUSED = "BOTH LISTS REFUSED";
const ACCOUNTS_REFUSED = "WHOSE PARTNER REFUSED";
const ACCOUNTS_REFUSED_NONE_WAIT = "WHOSE PARTNER REFUSED, and nothing waits";
const REQUESTS_REFUSED = "WHAT WAITS REFUSED";
const NOBODYS_PARTNER = "NOBODY'S RECOVERY PARTNER";
const RECORD_REFUSED = "THE RECORD REFUSED";
const FROZEN_NOT_COME = "A FROZEN ACCOUNT WHOSE REQUESTS DID NOT COME";
const FROZEN_WITH = "A FROZEN ACCOUNT WITH ITS REQUESTS";
const UNASKED_REREAD = "A RE-READ NOBODY ASKED FOR";
const QUIET = "NOTHING IS ASKED WHILE NOTHING HAPPENS";
const SHOWN_AGAIN = "SHOWN AGAIN, READ AGAIN";

/** Each plant: the file, the one place in it, what is put there, and the steps it must turn red (those and no other). */
const PLANTS = {
    "accounts-take-the-tab": { file: "main.js", find: "apart(security.partnerOf(who))", put: "security.partnerOf(who).then((value) => ({ value }))", red: [BOTH_REFUSED, ACCOUNTS_REFUSED, ACCOUNTS_REFUSED_NONE_WAIT] },
    "requests-take-the-tab": { file: "main.js", find: "apart(security.helping(who))", put: "security.helping(who).then((value) => ({ value }))", red: [BOTH_REFUSED, REQUESTS_REFUSED, NOBODYS_PARTNER, FROZEN_NOT_COME] },
    "not-asked-is-none": { file: "security-data.js", find: "return list == null ? null : list.map(", put: "return (list ?? []).map(", red: [FROZEN_NOT_COME] },
    "reason-on-the-screen": { file: "main.js", find: `details("help-unread", [["Reason", reasons]])`, put: `h("p", { class: "sub2", text: reasons })`, red: [BOTH_REFUSED, ACCOUNTS_REFUSED, REQUESTS_REFUSED, FROZEN_NOT_COME] },
    "again-reads-nothing": { file: "main.js", find: `data: { do: "read-again" }, onclick: () => void drawSecurity()`, put: `data: { do: "read-again" }, onclick: () => undefined`, red: [BOTH_REFUSED] },
    "record-says-nothing": { file: "main.js", find: `h("b", { text: "This account could not be read. " }), why(e)`, put: `h("b", { text: "" })`, red: [RECORD_REFUSED] },
    "nothing-waits-unsaid": { file: "main.js", find: `waits.length ? "What is waiting for you is shown below." : "Nothing is waiting for you."`, put: `"What is waiting for you is shown below."`, red: [ACCOUNTS_REFUSED_NONE_WAIT] },
    "nobody-gets-a-card": { file: "main.js", find: "if (noAccounts || accounts.length) {", put: "if (unread.length || accounts.length) {", red: [NOBODYS_PARTNER] },
    "unasked-reread-redraws": { file: "main.js", find: "if (quiet && unread.length) return;", put: "", red: [UNASKED_REREAD] },
    "timer-back": { file: "main.js", find: `window.addEventListener("focus", reread);`, put: `window.addEventListener("focus", reread);\nsetInterval(reread, 10000);`, red: [QUIET] },
    "dock-shown-unheard": { file: "main.js", find: "dock.onVisibility((shown) => shown && reread());", put: "", red: [QUIET, SHOWN_AGAIN] },
    "back-reads": { file: "main.js", find: "(shown) => shown && reread()", put: "() => reread()", red: [SHOWN_AGAIN] },
    "focus-unheard": { file: "main.js", find: `window.addEventListener("focus", reread);`, put: "", red: [UNASKED_REREAD, SHOWN_AGAIN] },
    "pageshow-unheard": { file: "main.js", find: `window.addEventListener("pageshow", reread);`, put: "", red: [SHOWN_AGAIN] },
    "reread-draws-nothing": { file: "main.js", find: "if (quiet && read === securityRead) return;", put: "if (quiet) return;", red: [SHOWN_AGAIN] },
};
const EVERY = process.env.PLANT === "every";
if (process.env.PLANT && !EVERY && !PLANTS[process.env.PLANT]) {
    console.error(`no such plant: ${process.env.PLANT} (every, ${Object.keys(PLANTS).join(", ")})`);
    process.exit(2);
}
/** The plant of the round that runs now (none: the site as it is). */
let plant = EVERY || !process.env.PLANT ? undefined : PLANTS[process.env.PLANT];

/** A file of the site as this round serves it: as it is, or with `planted` (the round's one plant) in it. */
const served = (name, planted = plant) => {
    const text = fs.readFileSync(path.join(site, name), "utf8");
    if (planted?.file !== name) return text;
    // (Written at once: what is said to a pipe just before the program ends may not arrive.)
    if (text.split(planted.find).length !== 2) {
        fs.writeSync(2, `the plant at "${planted.find}": its place is ${text.includes(planted.find) ? "more than once" : "not"} in ${name}: the plant is out of date\n`);
        process.exit(2);
    }
    return text.replace(planted.find, () => planted.put);
};
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8" };
const FILES = new Set(fs.readdirSync(site).filter((name) => path.extname(name) in TYPES));
const POLICY = fs.readFileSync(path.join(site, "_csp"), "utf8").trim().replaceAll("{{root}}", ROOT);
// (A plant is looked for before anything is walked: one that is out of date stops the run here.)
for (const one of EVERY ? Object.values(PLANTS) : plant ? [plant] : []) served(one.file, one);

// THE STAND-IN FOR THE SHARED LIBRARY: the names the page's modules take from it, and no more. What it answers is the
// step's table (`window.__standIn`, there before any script of the page): who is signed in, and for each call of the
// plugin `{ value }` or `{ refuse: <words> }`. Every call is written down (`window.__asked`), at the call itself.
// SHOWN OR NOT (`dock.onVisibility`): the library tells a page's handlers whenever the page is shown to the person
// or no longer is (in the dock by the dock's word, at the page's own address by the document's). Here the handlers
// are kept, and the walk tells them (`window.__shown(true | false)`).
const STAND_IN = `
const table = () => globalThis.__standIn;
const hearShown = new Set();
globalThis.__shown = (shown) => {
    for (const handler of [...hearShown]) handler(shown);
};
export const dock = { onVisibility: (handler) => (hearShown.add(handler), () => void hearShown.delete(handler)) };
export const account = { ready: Promise.resolve(table().who), on: () => () => undefined, manage: () => undefined, signIn: () => undefined };
export const leaveField = () => undefined;
export const quietField = (field) => field;
export const ownsTab = () => false;
export const fingerprintWords = (hex) => (String(hex).match(/.{1,4}/g) ?? []).join(" ");
export const getSupervisor = () => ({
    functionCall: async ({ service, plugin, intf, method, params }) => {
        const call = service + ":" + plugin + "/" + intf + "." + method;
        globalThis.__asked.push(call + "(" + JSON.stringify(params) + ")");
        const answer = table().answers[call];
        if (!answer) throw new Error("THE STAND-IN HAS NO ANSWER for " + call);
        if ("refuse" in answer) throw new Error(answer.refuse);
        return structuredClone(answer.value);
    },
});
`;

// ---------------------------------------------------------------- the sample, written here

const ME = "mia4ap";
/** A key as the plugin hands one (`key-info`): text between the two lines of a PEM, the 32 bytes of the hash of what checks it (made up here: 1 to 32), who holds that code now, the sequence. */
const keyOf = (ending, seq) => ({ key: `-----BEGIN PUBLIC KEY-----\nSAMPLEsampleSAMPLEsampleSAMPLE${ending}\n-----END PUBLIC KEY-----\n`, checker: Array.from({ length: 32 }, (_, at) => at + 1), checkerAccount: "verify-k1", seq });
/** An account's record as the plugin hands one (`account-status`). `recoveryRequests` is left out where `requests` is undefined: NOT ASKED. */
const statusOf = (account, { state = "normal", until = null, partner = null, pending = null, requests } = {}) => ({
    account,
    owner: keyOf("ownerKEY", 1),
    active: keyOf("activKEY", 3),
    partner,
    pauseSeconds: 86400,
    freezeSeconds: 604800,
    state,
    stateSince: null,
    stateUntil: until,
    pending,
    ...(requests === undefined ? {} : { recoveryRequests: requests }),
});
const requestOf = (id) => ({ id, owner: keyOf("newOWNER", 2), active: keyOf("newACTIV", 4), time: "2026-12-20T10:00:00.000Z" });
/** The person's own record: a recovery partner, nothing pending, and (as `get-status` answers) the requests NOT ASKED. */
const MINE = statusOf(ME, { partner: "pat7ap" });
/** The words of a build of the plugin that reads neither list (a package set from before both were read whole). */
const NOT_YET = "The account's record cannot be read: a recovery partner's lists cannot be read by this build yet";
const HOST_DOWN = "host: the node did not answer";

const STATUS = "auth-sig:plugin/queries.get-status";
const ACCOUNTS = "auth-sig:plugin/queries.get-partner-accounts";
const REQUESTS = "auth-sig:plugin/queries.get-partner-requests";

/** The page's own sentences where a list could not be read: the card's title for each list alone and for both, and what it says under it. */
const ACCOUNTS_UNREAD = "Whose recovery partner you are could not be read just now";
const REQUESTS_UNREAD = "What is waiting for you could not be read just now";
const BOTH_UNREAD = "The people you can help could not be read just now";
const CANNOT_SAY = "Until they are, this page cannot say whether anything is waiting for you.";
const SHOWN_BELOW = "What is waiting for you is shown below.";
const NOTHING_WAITS = "Nothing is waiting for you.";
const PARTNER_OF = (accounts) => `You are the recovery partner of ${accounts.map((a) => `@${a}`).join(", ")}.`;
const RECORD_UNREAD = "This account could not be read.";
const HELP_HEADING = "People you can help";
const RECORD_CARDS = ["status", "sign-in-key", "owner-key", "recovery"];

// ------------------------------------------------------------------------------- the walk

/** The steps that failed in the round that runs now, by name. */
let red = [];
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
const browser = await chromium.launch({ executablePath: exe, headless: true });

/** What the tab shows now: each card with its marks; the card that says a list could not be read; the headings; each help card's presses; the tab's words; what was asked. */
const look = (page) =>
    page.evaluate(() => {
        const words = (e) => (e ? e.textContent.replace(/\s+/g, " ").trim() : "");
        const tab = document.getElementById("tab");
        const unread = tab.querySelector('[data-card="help-unread"]');
        return {
            cards: [...tab.querySelectorAll("[data-card]")].map((e) => ({ ...e.dataset })),
            unread: unread && { lists: unread.dataset.unread, title: words(unread.querySelector("h3")), under: words(unread.querySelector(".sub2")), can: [...unread.querySelectorAll("button[data-do]")].map((b) => `${b.dataset.do}: ${words(b)}`), details: words(unread.querySelector("[data-details] .inner")), words: words(unread) },
            headings: [...tab.querySelectorAll("h2")].map(words),
            acts: [...tab.querySelectorAll('[data-card="help"]')].map((card) => ({ account: card.dataset.account, what: card.dataset.what, words: words(card), can: [...card.querySelectorAll("[data-do]")].map((b) => b.dataset.do) })),
            text: words(tab),
            asked: [...globalThis.__asked],
        };
    });

/**
 * One step, `name` and what it holds (`label`): the page loaded anew with `answers`, drawn (the tab is there), and
 * `fn` given what it shows and the page. `prepare`: what a step does to its page before anything is loaded in it.
 * (In a run of every plant a step that passes is not printed.)
 */
const step = async (name, label, answers, fn, prepare = () => undefined) => {
    const context = await browser.newContext({ viewport: { width: 1100, height: 800 } });
    const faults = [];
    try {
        await context.route("**/*", (route) => {
            const url = new URL(route.request().url());
            const name = url.pathname === "/" ? "index.html" : url.pathname.slice(1);
            const headers = { "Cache-Control": "no-store", ...(name === "index.html" ? { "Content-Security-Policy": POLICY } : {}) };
            if (url.origin !== ORIGIN) return faults.push(`the page asked for ${url.origin}${url.pathname}`), route.abort();
            if (name === "common/common-lib.js") return route.fulfill({ status: 200, contentType: TYPES[".js"], headers, body: STAND_IN });
            // (The person's theme, read before anything is drawn: nothing of this walk.)
            if (name === "common/preferences.js") return route.fulfill({ status: 200, contentType: TYPES[".js"], headers, body: "" });
            if (!FILES.has(name)) return faults.push(`the page asked for ${url.pathname}, which is no file of the site`), route.fulfill({ status: 404, body: "" });
            return route.fulfill({ status: 200, contentType: TYPES[path.extname(name)], headers, body: served(name) });
        });
        const page = await context.newPage();
        page.on("pageerror", (e) => faults.push(`the page threw: ${String(e?.message ?? e).slice(0, 200)}`));
        await page.addInitScript((table) => {
            globalThis.__standIn = table;
            globalThis.__asked = [];
        }, { who: ME, answers });
        await prepare(page);
        await page.goto(`${ORIGIN}/#/security`);
        await page.waitForSelector("#tab", { timeout: T });
        const note = await fn(await look(page), page);
        expect(faults.length === 0, `the step's own faults: ${faults.join(" | ")}`);
        if (!EVERY) console.log(`PASS ${name}${label}${note ? " — " + note : ""}`);
    } catch (e) {
        red.push(name);
        const words = `${String(e?.message ?? e).slice(0, 700)}${faults.length ? ` [faults: ${faults.join(" | ").slice(0, 300)}]` : ""}`;
        console.log(EVERY ? `     red: ${name} — ${words.slice(0, 260)}` : `FAIL ${name}${label} — ${words}`);
    } finally {
        await context.close();
    }
};
const names = (shown) => shown.cards.map((c) => c.card);
const said = (shown) => `cards [${names(shown).join(", ")}]; ${shown.unread ? `could not be read (${shown.unread.lists}): "${shown.unread.title}" / "${shown.unread.under}" [${shown.unread.can.join(", ")}]` : "no card says a list could not be read"}; headings [${shown.headings.join(", ")}]`;
/** The record's four cards are drawn, and they are the sample's: the two keys by their numbers, the partner by name. */
const recordDrawn = (shown) => {
    expect(RECORD_CARDS.every((card) => names(shown).includes(card)), `the record's cards are not all drawn. ${said(shown)}`);
    const of = (card) => shown.cards.find((c) => c.card === card);
    expect(of("status").state === "ok" && of("sign-in-key").sequence === "3" && of("owner-key").sequence === "1" && of("recovery").partner === "pat7ap", `the record's cards are not the sample's: ${JSON.stringify(RECORD_CARDS.map(of))}`);
    expect(!names(shown).includes("unread") && !shown.text.includes(RECORD_UNREAD), `the tab says the account could not be read. ${said(shown)}`);
};
/** The one card that says which list could not be read: its mark, its title, what it says under it, and its one press, "Try again". */
const unreadIs = (shown, lists, title, under) =>
    expect(
        shown.unread && shown.unread.lists === lists && shown.unread.title === title && shown.unread.under === under && shown.unread.can.join(" | ") === "read-again: Try again",
        `the card that says what could not be read is not (${lists}) "${title}" / "${under}" with the one press "Try again". ${said(shown)}`,
    );
/** NOTHING OF THE REASON IS ON THE SCREEN until Details is asked for; then it is there, whole. (`shown`: before the press.) */
const reasonBehindDetails = async (shown, page, reason, words) => {
    for (const word of words) expect(!shown.text.includes(word), `the tab says "${word}" outside Details: ${shown.unread?.words}`);
    expect(shown.unread.details === "", `Details is open before anybody asked: ${shown.unread.details}`);
    await page.click('[data-card="help-unread"] [data-details] button.sum');
    const open = await look(page);
    expect(open.unread.details === `Reason${reason}`, `Details says "${open.unread.details}"`);
};

/**
 * WHAT SHOWS THE PAGE AGAIN, each fired IN THE PAGE; each gives how many questions the page had asked before it, and
 * how many when the event's dispatch returned. (The page's handler starts its read inside the dispatch, and the
 * stand-in writes a call down at the call: an event that asked nothing is known at once, without a wait.)
 */
const TO_THE_FRONT = () => {
    const before = globalThis.__asked.length;
    globalThis.__shown(true);
    return [before, globalThis.__asked.length];
};
const TO_THE_BACK = () => {
    const before = globalThis.__asked.length;
    globalThis.__shown(false);
    return [before, globalThis.__asked.length];
};
const FOCUSED = () => {
    const before = globalThis.__asked.length;
    window.dispatchEvent(new Event("focus"));
    return [before, globalThis.__asked.length];
};
const FROM_THE_CACHE = () => {
    const before = globalThis.__asked.length;
    window.dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true }));
    return [before, globalThis.__asked.length];
};
/** The page is shown again by `fire` (`what`, in words): it asks at once, and its three questions are then SEEN. Gives how many it had asked before. */
const shownAgainBy = async (page, what, fire) => {
    const [before, at] = await page.evaluate(fire);
    expect(at > before, `${what}, the page asked nothing of the node`);
    await page.waitForFunction((n) => globalThis.__asked.length >= n + 3, before, { timeout: T });
    return before;
};

/** Every step, once, on the site as this round serves it. */
const walk = async () => {
    await step(
        ALL_READ,
        `: the record's four cards, and under "${HELP_HEADING}" the card that nothing waits, naming whose partner the person is; no card says that anything could not be read`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: [statusOf("bo5ap", { partner: ME, requests: [] }), statusOf("cy6ap", { partner: ME, requests: [] })] }, [REQUESTS]: { value: [] } },
        (shown) => {
            recordDrawn(shown);
            expect(shown.headings.length === 1 && shown.headings[0] === HELP_HEADING, `the headings are [${shown.headings.join(", ")}]`);
            const none = shown.cards.find((c) => c.card === "help-none");
            expect(none?.accounts === "bo5ap cy6ap", `the card of nothing waiting names "${none?.accounts}". ${said(shown)}`);
            expect(!shown.unread, said(shown));
            // (The page asks its three questions for the person signed in, and for nobody else. It may have asked them
            // again by now: it reads again when its window is shown.)
            expect(new Set(shown.asked).size === 3 && shown.asked.every((call) => call.endsWith(`(["${ME}"])`)), `the page asked: ${shown.asked.join("; ")}`);
            return said(shown);
        },
    );

    await step(
        BOTH_REFUSED,
        ` (a build of the plugin that reads neither): the record's four cards are drawn all the same; under "${HELP_HEADING}" ONE card says in plain words that it could not be read just now, with "Try again"; the reason is behind Details, said once; and "Try again", once the lists answer, draws what they say`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { refuse: NOT_YET }, [REQUESTS]: { refuse: NOT_YET } },
        async (shown, page) => {
            recordDrawn(shown);
            expect(shown.headings.length === 1 && shown.headings[0] === HELP_HEADING, `the headings are [${shown.headings.join(", ")}]`);
            unreadIs(shown, "accounts requests", BOTH_UNREAD, CANNOT_SAY);
            expect(!names(shown).includes("help-none") && !names(shown).includes("help") && !shown.text.includes("Nothing is waiting for you"), `a card says what waits, of lists that were not read. ${said(shown)}`);
            await reasonBehindDetails(shown, page, `${NOT_YET}.`, ["build", "record cannot be read", "plugin"]);
            // "TRY AGAIN" READS, AND IT IS THE PRESS THAT DOES. The page also reads again by itself when it is shown
            // again; such a read, where it cannot read a list, draws nothing. So with the lists STILL refusing, a
            // card drawn ANEW after the press (the one that was there is marked) is the press's.
            await page.evaluate(() => void (document.querySelector('[data-card="help-unread"]').dataset.seen = "before the press"));
            await page.click('[data-card="help-unread"] [data-do="read-again"]');
            const pressed = await look(page);
            const card = pressed.cards.find((c) => c.card === "help-unread");
            expect(card && card.seen === undefined, `"Try again", with the lists still refusing, did not read again and draw the card anew: ${card ? "the card is the one from before the press" : "no card"}`);
            unreadIs(pressed, "accounts requests", BOTH_UNREAD, CANNOT_SAY);
            // THEN, with the lists answering: the section is what they say, and the card is gone.
            await page.evaluate(([accounts, requests, answer]) => void Object.assign(globalThis.__standIn.answers, { [accounts]: answer, [requests]: { value: [] } }), [ACCOUNTS, REQUESTS, { value: [statusOf("bo5ap", { partner: ME, requests: [] })] }]);
            await page.click('[data-card="help-unread"] [data-do="read-again"]');
            const again = await look(page);
            expect(!again.unread && again.cards.find((c) => c.card === "help-none")?.accounts === "bo5ap", `after "Try again" with the lists answering: ${said(again)}`);
            recordDrawn(again);
            return `${said(shown)}; after "Try again": ${said(again)}`;
        },
    );

    await step(
        ACCOUNTS_REFUSED,
        `, what waits read (one change that waits for the person): the record's cards, one card for whose partner the person is, which says that what waits is shown below, and the request's card with its two answers; no card names whose partner`,
        {
            [STATUS]: { value: MINE },
            [ACCOUNTS]: { refuse: HOST_DOWN },
            [REQUESTS]: { value: [statusOf("bo5ap", { state: "paused", until: "2026-12-28T10:00:00.000Z", partner: ME, pending: { kind: "partner", owner: null, partner: "dee8ap", pauseSeconds: null, freezeSeconds: null, requested: "2026-12-26T10:00:00.000Z" }, requests: [] })] },
        },
        async (shown, page) => {
            recordDrawn(shown);
            unreadIs(shown, "accounts", ACCOUNTS_UNREAD, SHOWN_BELOW);
            expect(shown.acts.length === 1 && shown.acts[0].account === "bo5ap" && shown.acts[0].what === "change-partner" && shown.acts[0].can.join(" ") === "reject confirm", `the request's card is ${JSON.stringify(shown.acts)}`);
            expect(!names(shown).includes("help-none"), `a card names whose partner the person is, which was not read. ${said(shown)}`);
            // (The reason's kind, `host: `, is a program's and is shown nowhere.)
            await reasonBehindDetails(shown, page, "the node did not answer.", ["node", "host"]);
            return said(shown);
        },
    );

    await step(
        ACCOUNTS_REFUSED_NONE_WAIT,
        ` (that list was read, and is empty): the one card for whose partner the person is says "Nothing is waiting for you.", which is what the list that WAS read told; no card of a request, and no card names whose partner`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { refuse: HOST_DOWN }, [REQUESTS]: { value: [] } },
        (shown) => {
            recordDrawn(shown);
            expect(shown.headings.length === 1 && shown.headings[0] === HELP_HEADING, `the headings are [${shown.headings.join(", ")}]`);
            unreadIs(shown, "accounts", ACCOUNTS_UNREAD, NOTHING_WAITS);
            expect(shown.acts.length === 0 && !names(shown).includes("help-none"), `a card of a request, or one that names whose partner the person is. ${said(shown)}`);
            return said(shown);
        },
    );

    await step(
        REQUESTS_REFUSED,
        `, whose partner read: the record's cards, the heading, and one card in the place of the requests, which names whose partner the person is; the page does NOT say that nothing waits`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: [statusOf("bo5ap", { partner: ME, requests: [] })] }, [REQUESTS]: { refuse: HOST_DOWN } },
        async (shown, page) => {
            recordDrawn(shown);
            expect(shown.headings.length === 1 && shown.headings[0] === HELP_HEADING, `the headings are [${shown.headings.join(", ")}]`);
            unreadIs(shown, "requests", REQUESTS_UNREAD, PARTNER_OF(["bo5ap"]));
            expect(!names(shown).includes("help-none") && !shown.text.includes("Nothing is waiting for you"), `the page says nothing waits, of a list that was not read. ${said(shown)}`);
            await reasonBehindDetails(shown, page, "the node did not answer.", ["node", "host"]);
            return said(shown);
        },
    );

    await step(
        NOBODYS_PARTNER,
        ` (that list was read, and is empty), and what waits refused: the record's cards and nothing more; no "${HELP_HEADING}", and no card that anything could not be read: nothing can wait for somebody who is nobody's partner`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: [] }, [REQUESTS]: { refuse: HOST_DOWN } },
        (shown) => {
            recordDrawn(shown);
            expect(shown.headings.length === 0 && !shown.unread && shown.acts.length === 0 && !names(shown).includes("help-none"), said(shown));
            // (Both lists were asked: that nothing is said of them is the page's choice, not a question it did not ask.)
            expect(new Set(shown.asked).size === 3, `the page asked: ${shown.asked.join("; ")}`);
            return said(shown);
        },
    );

    await step(
        RECORD_REFUSED,
        `: the tab is the one card that the account could not be read, with the reason; no card of a record, no "${HELP_HEADING}", and the lists are not asked`,
        { [STATUS]: { refuse: HOST_DOWN }, [ACCOUNTS]: { value: [] }, [REQUESTS]: { value: [] } },
        (shown) => {
            expect(names(shown).join(" ") === "unread", `the tab's cards are [${names(shown).join(", ")}]`);
            expect(shown.text.replace(/^⚠ ?/, "").startsWith(`${RECORD_UNREAD} the node did not answer.`), `the tab says: ${shown.text.slice(0, 200)}`);
            expect(shown.headings.length === 0 && !shown.unread, said(shown));
            expect(shown.asked.length >= 1 && shown.asked.every((call) => call.startsWith(STATUS)), `the page asked: ${shown.asked.join("; ")}`);
            return shown.text.slice(0, 120);
        },
    );

    await step(
        FROZEN_NOT_COME,
        ` in the list of what waits: it is NOT drawn as an account with nothing to answer; what waits could not be read, and Details names the account`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: [statusOf("bo5ap", { partner: ME, requests: [] })] }, [REQUESTS]: { value: [statusOf("bo5ap", { state: "frozen", until: "2027-01-02T10:00:00.000Z", partner: ME })] } },
        async (shown, page) => {
            recordDrawn(shown);
            expect(shown.acts.length === 0 && !shown.text.includes("There is nothing to answer"), `the account is drawn as one with nothing to answer: ${JSON.stringify(shown.acts)}`);
            unreadIs(shown, "requests", REQUESTS_UNREAD, PARTNER_OF(["bo5ap"]));
            await reasonBehindDetails(shown, page, "The recovery requests of @bo5ap did not come with the list.", ["did not come"]);
            return said(shown);
        },
    );

    await step(
        FROZEN_WITH,
        `: with none waiting its card says there is nothing to answer and has no press; with one waiting the card is the request's, with Reject and Unfreeze`,
        {
            [STATUS]: { value: MINE },
            [ACCOUNTS]: { value: [statusOf("bo5ap", { partner: ME, requests: [] }), statusOf("cy6ap", { partner: ME, requests: [] })] },
            [REQUESTS]: { value: [statusOf("bo5ap", { state: "frozen", until: "2027-01-02T10:00:00.000Z", partner: ME, requests: [] }), statusOf("cy6ap", { state: "frozen", until: "2027-01-02T10:00:00.000Z", partner: ME, requests: [requestOf(7)] })] },
        },
        (shown) => {
            recordDrawn(shown);
            expect(!shown.unread, said(shown));
            const [none, one] = shown.acts;
            expect(shown.acts.length === 2 && none.account === "bo5ap" && none.what === "frozen" && none.can.length === 0 && none.words.includes("There is nothing to answer until @bo5ap sends new keys."), `the card of the account with no request is ${JSON.stringify(none)}`);
            expect(one.account === "cy6ap" && one.what === "recover" && one.can.join(" ") === "reject-recovery unfreeze", `the card of the account with a request is ${JSON.stringify(one)}`);
            return shown.acts.map((card) => `${card.account}: ${card.what} [${card.can.join(", ")}]`).join("; ");
        },
    );

    const WAITS = [statusOf("bo5ap", { state: "paused", until: "2026-12-28T10:00:00.000Z", partner: ME, pending: { kind: "partner", owner: null, partner: "dee8ap", pauseSeconds: null, freezeSeconds: null, requested: "2026-12-26T10:00:00.000Z" }, requests: [] })];
    await step(
        UNASKED_REREAD,
        ` (the page reads again by itself when its window is shown again) THAT CANNOT READ THE LISTS: what was drawn stays, the request's card with its two answers; no card says that anything could not be read`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: [statusOf("bo5ap", { partner: ME, requests: [] })] }, [REQUESTS]: { value: WAITS } },
        async (shown, page) => {
            const drawn = (now) => now.acts.length === 1 && now.acts[0].account === "bo5ap" && now.acts[0].can.join(" ") === "reject confirm" && !now.unread;
            recordDrawn(shown);
            expect(drawn(shown), `before the re-read: ${said(shown)}`);
            // The lists stop answering, and the window is shown again: the page asks its three questions once more.
            const asked = await page.evaluate(([accounts, requests, refusal]) => (Object.assign(globalThis.__standIn.answers, { [accounts]: refusal, [requests]: refusal }), globalThis.__asked.length), [ACCOUNTS, REQUESTS, { refuse: HOST_DOWN }]);
            await shownAgainBy(page, "its window focused", FOCUSED);
            // (The stand-in answers without a wait: by the next look the re-read has done all it does.)
            const after = await look(page);
            expect(after.asked.slice(asked).filter((call) => call.startsWith(ACCOUNTS) || call.startsWith(REQUESTS)).length >= 2, `the re-read did not ask the lists: ${after.asked.slice(asked).join("; ")}`);
            recordDrawn(after);
            expect(drawn(after), `after a re-read nobody asked for, which could not read the lists: ${said(after)}`);
            return said(after);
        },
    );

    const HELPS = [statusOf("bo5ap", { partner: ME, requests: [] })];
    await step(
        QUIET,
        `: over a minute of the page's own clock, in which nothing happens, the page asks the node NOTHING. The minute is run forward by this walk (nothing is waited for), and the span is closed by a read that is seen: the page told that it is shown again asks its three questions`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: HELPS }, [REQUESTS]: { value: [] } },
        async (shown, page) => {
            recordDrawn(shown);
            const atLoad = shown.asked.length;
            // A MINUTE OF THE PAGE'S CLOCK: every timer of the page that falls due in it runs, now.
            await page.clock.runFor(61_000);
            const quiet = await page.evaluate(() => [...globalThis.__asked]);
            expect(quiet.length === atLoad, `while a minute of the page's clock passed and nothing happened, the page asked the node ${quiet.length - atLoad} time(s): ${quiet.slice(atLoad, atLoad + 3).join("; ")} …`);
            await shownAgainBy(page, "told that it is shown again (the end of the span)", TO_THE_FRONT);
            return `${atLoad} questions at the load; none over 61 s of the page's clock; its three when it was shown again`;
        },
        // (The page's clock is this walk's from before the page is loaded: time goes on by itself until it is run forward.)
        (page) => page.clock.install(),
    );

    await step(
        SHOWN_AGAIN,
        `: whatever shows the page again makes it ask its three questions and draw what they NOW say: told that it is in front again (told that it went to the back, it asks nothing), its window focused, shown from the browser's cache`,
        { [STATUS]: { value: MINE }, [ACCOUNTS]: { value: HELPS }, [REQUESTS]: { value: [] } },
        async (shown, page) => {
            const nothingWaits = (now) => now.acts.length === 0 && now.cards.find((c) => c.card === "help-none")?.accounts === "bo5ap" && !now.unread;
            const oneWaits = (now) => now.acts.length === 1 && now.acts[0].account === "bo5ap" && now.acts[0].can.join(" ") === "reject confirm" && !names(now).includes("help-none") && !now.unread;
            /** What waits for the person, from now on. */
            const waits = (value) => page.evaluate(([requests, answer]) => void (globalThis.__standIn.answers[requests] = answer), [REQUESTS, { value }]);
            recordDrawn(shown);
            expect(nothingWaits(shown), `before anything happened: ${said(shown)}`);
            // TO THE BACK (a change waits by now): nothing is asked, and nothing is drawn of it.
            await waits(WAITS);
            const [before, at] = await page.evaluate(TO_THE_BACK);
            expect(at === before, `told that it went to the back, the page asked the node ${at - before} time(s)`);
            const seen = [];
            for (const [what, fire, value, drawn, words] of [
                ["told that it is in front again", TO_THE_FRONT, WAITS, oneWaits, "the change that waits by now"],
                ["its window focused", FOCUSED, [], nothingWaits, "that nothing waits any more"],
                ["shown from the browser's cache", FROM_THE_CACHE, WAITS, oneWaits, "the change that waits again"],
            ]) {
                await waits(value);
                await shownAgainBy(page, what, fire);
                // (The stand-in answers without a wait: by the next look the re-read has done all it does.)
                const now = await look(page);
                expect(drawn(now), `${what}, the page read again and did not draw ${words}: ${said(now)}`);
                recordDrawn(now);
                seen.push(`${what}: [${names(now).slice(RECORD_CARDS.length).join(", ")}]`);
            }
            return seen.join("; ");
        },
    );
};

// THE ROUNDS. One: the site as it is, or with the one plant named; it passes only if no step fails. Every plant: a
// round for each, and the run passes only if each round's red steps are exactly the plant's.
let wrong = 0;
try {
    for (const name of EVERY ? Object.keys(PLANTS) : [process.env.PLANT]) {
        if (EVERY) plant = PLANTS[name];
        if (EVERY) console.log(`PLANT=${name} (${plant.file}), its round:`);
        red = [];
        await walk();
        if (!EVERY) continue;
        const named = PLANTS[name].red;
        const notNamed = red.filter((one) => !named.includes(one)), green = named.filter((one) => !red.includes(one));
        const exact = notNamed.length === 0 && green.length === 0;
        if (!exact) wrong += 1;
        console.log(`${exact ? "PASS" : "FAIL"} PLANT=${name}: red [${red.join(" | ")}]${exact ? ", exactly the steps named for it" : `; NAMED AND GREEN [${green.join(" | ")}]; RED AND NOT NAMED [${notNamed.join(" | ")}]`}`);
    }
} finally {
    await browser.close();
}
if (EVERY) {
    console.log(wrong ? `${wrong} plant(s) did NOT turn red exactly the steps named` : `every plant (${Object.keys(PLANTS).length}) turned red exactly the steps named for it`);
    process.exit(wrong ? 1 : 0);
}
console.log(red.length ? `${red.length} step(s) FAILED${process.env.PLANT ? ` with PLANT=${process.env.PLANT}` : ""}` : `all passed${process.env.PLANT ? ` WITH PLANT=${process.env.PLANT}: the plant shows nothing` : ""}`);
process.exit(red.length ? 1 : 0);
