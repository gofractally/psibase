// `carryOn` (./signup-steps.mjs) PRESSES THE BUTTON OF A SCREEN OF THE VAULT ONCE (gofractally/psibase#3202): CHECKED
// IN A HEADLESS BROWSER, WITHOUT A CHAIN, A NODE, OR ANYTHING THAT LISTENS. The function itself is run, for a visitor
// of a real browser, over STAND-IN PAGES: every address the browser asks for is answered by this script before
// anything is sent (the hosts are made up, under a name that is nobody's: network.test). The stand-ins for the vault's
// pages put their button up and take it away as the vault's pages do, and tell this script of each press as it is
// made. WHAT IS HELD OF THE PRESSES IS HELD AGAINST THAT, and what `carryOn` says it pressed is held against it too.
//
//   1. A SIGN-UP THAT ENDS WELL (the sign-up service's page, the invite's page and its name, the vault's window and
//      its "Create the passkey", Home, on to the app, "Continue as", the vault's question, whose button is not active
//      at first): the visitor is in the app, every button was pressed once, and `did` is what it always was; AND IT
//      WRITES ITS ONE LINE, WHOLE: that it came to the app (by the app's name alone), the things done, and every
//      press in order, by its button and its heading;
//   2. THE DEAD END OF THE ISSUE (a screen whose button leads to the passkey and back to itself, at an address that
//      differs each time): it stops at the second showing, names the screen, its words and how often it came, and the
//      button was pressed ONCE; it writes no line (nor does the carrying of 10, which ends at its limit);
//   3. A CIRCLE OF TWO SCREENS: it stops where the first comes back, and each was pressed once;
//   4. A SCREEN WHOSE PRESS TAKES ITS TIME, the button still up meanwhile: not taken for a second showing;
//   5. THE SAME, where the page writes the button's words again meanwhile (the vault's own page does): the same;
//   6. A SCREEN THAT IS TAKEN AWAY AND PUT UP AGAIN IN THE SAME DOCUMENT, faster than this looks ("Try again"): that
//      is a second showing, and it stops there;
//   7. SCREENS THAT SHARE WORDS (the same button under another heading; the same heading with another button; the
//      same heading and button on another page): four screens, each pressed once;
//   8. A SCREEN THAT WENT BEFORE ITS BUTTON COULD BE PRESSED, and comes again later: no press was made of it, none is
//      made on what came in its place, and when it comes again it is pressed;
//   9. A BUTTON THAT IS NEVER ACTIVE, 10. A SCREEN THAT STAYS AFTER ITS PRESS, and 11. A PRESS THAT LEADS NOWHERE:
//      what is said at the limit (`limit`): which screen is still up, and whether it was pressed; or none;
//   12. TWO CARRYINGS, ONE AFTER THE OTHER, EACH MEETING THE SAME SCREEN ONCE: neither is the other's second showing.
//
// A carrying that does not end is ended BY THIS TEST, and said as that with what was pressed how often in what time:
// `carryOn` as it was before this pressed the dead end's button for as long as it was let.
//
// WHAT A CARRYING WRITES ON STANDARD OUTPUT IS CAUGHT HERE, in this process: `console.log` is this test's while a
// carrying runs, and is given back (`listened`). No line of a carrying is among what this test prints.
//
// NOT HELD HERE: anything of the vault's real pages, of a passkey, or of a chain. No screen is allowed twice (see the
// rule, at `vaultButton`), so there is no case of one.
//
//       PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> node e2e/carry-on.selftest.mjs
// (CHROME: the browser's program, where the library's own is not to be used. Chromium only: the device of passkeys
// that `equip` gives a page is Chromium's.) Four cases are run at a time. Ends with 0, with 1 where anything is red,
// and with 2 where it could not be run (no library, or no browser).
import { AsyncLocalStorage } from "node:async_hooks";
import { createRequire } from "node:module";
import path from "node:path";

import { carryOn, equip } from "./signup-steps.mjs";

let chromium;
try {
    ({ chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core"));
} catch (error) {
    console.error(`NOT RUN: playwright-core was not found (PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core): ${error.message.split("\n")[0]}`);
    process.exit(2);
}

const ROOT = "network.test";
const APP = `app.${ROOT}`;
const VAULT = `vault.${ROOT}`;
const NAME = "ada7";
const IN = `https://${APP}/?in=1`;
const QUESTION = [`Let ${APP} use ${NAME}?`, `Let ${APP} use ${NAME}`];

// ------------------------------------------------------------------ the stand-in pages
const html = (title, body) => `<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><title>${title} (a stand-in)</title></head>\n<body>${body}</body></html>\n`;
/**
 * A page of the vault: a heading, a button, and what the page does (`road`, the body of a function that may wait).
 * AS THE VAULT'S PAGES DO IT: `screen` puts a heading up and takes the button away; `button` puts the button up with
 * its words, not active for `inactive` ms where that is given, and ends when it is pressed.
 */
const vaultPage = (road) =>
    html(
        "Vault",
        `<main><h1 id="title"></h1><button class="primary" id="act" hidden></button></main>
<script>
const act = document.getElementById("act");
const title = document.getElementById("title");
const later = (ms) => new Promise((done) => setTimeout(done, ms));
const never = new Promise(() => {});
const to = (address) => location.replace(address);
const screen = (heading) => {
    title.textContent = heading;
    act.hidden = true;
};
const button = (words, inactive = 0) =>
    new Promise((done) => {
        act.textContent = words;
        act.disabled = inactive > 0;
        if (inactive > 0 && Number.isFinite(inactive)) setTimeout(() => (act.disabled = false), inactive);
        act.hidden = false;
        act.onclick = () => done();
    });
// (What this test counts by: each press, told as it is made.)
act.addEventListener("click", () => void pressedHere(JSON.stringify({ at: location.host + location.pathname, heading: title.textContent, button: act.textContent })));
(async () => {
${road}
})();
</script>`,
    );
const plain = (heading) => html(heading, `<main><h1>${heading}</h1></main>`);
/** The app: a visitor it does not know is sent to sign in (its "Sign in" is up meanwhile); one it knows is in. */
const app = (url) =>
    url.searchParams.get("in") === "1"
        ? html("The app", `<main><h1>The app</h1><p>Signed in as ${NAME}.</p></main>`)
        : html("The app", `<main><h1>The app</h1><button type="button" id="signin">Sign in</button></main>\n<script>setTimeout(() => location.replace("https://supervisor.${ROOT}/sign-in.html?app=${APP}"), 200);</script>`);
/** The vault's question on the way into the app, answered at once, and the app after it. */
const question = `screen(${JSON.stringify(QUESTION[0])});\nawait button(${JSON.stringify(QUESTION[1])});\nto(${JSON.stringify(IN)});`;

/** The whole way of a sign-up (case 1). */
const SIGN_UP = {
    [`x-signup.${ROOT}/`]: html(
        "Sign up",
        `<main><h1>Sign up</h1><p id="lede">Choose how to sign up.</p><div id="providers"><button type="button">With an invitation</button></div></main>
<script>document.querySelector("#providers button").onclick = () => location.assign("https://invite.${ROOT}/?ticket=1");</script>`,
    ),
    [`invite.${ROOT}/`]: html(
        "Invitation",
        `<main><h1>Choose your name</h1><form><input id="handle" autocomplete="off"><p id="handle-says"></p><button type="submit">Create passkey</button></form></main>
<script>
const handle = document.getElementById("handle");
handle.oninput = () => (document.getElementById("handle-says").textContent = handle.value ? handle.value + " is free" : "");
document.querySelector("form").onsubmit = (event) => {
    event.preventDefault();
    window.open("https://${VAULT}/passkey.html?do=create&name=" + encodeURIComponent(handle.value));
};
</script>`,
    ),
    // (The passkey was asked for before the window had the device: the page offers the press.)
    [`${VAULT}/passkey.html`]: vaultPage(`screen("Creating your passkey");\nawait button("Create the passkey");\nscreen("One moment");\nawait later(200);\nto("https://home.${ROOT}/");`),
    [`home.${ROOT}/`]: plain("Home"),
    [`${APP}/`]: app,
    [`supervisor.${ROOT}/sign-in.html`]: html(
        "Sign in",
        `<main><h1>Sign in</h1><button type="button" id="as">Continue as ${NAME}</button></main>
<script>document.getElementById("as").onclick = () => location.assign("https://${VAULT}/grant.html?app=${APP}&account=${NAME}&pk=" + Math.random().toString(36).slice(2));</script>`,
    ),
    // (As the vault's question: its button is not active until the page has been there a moment.)
    [`${VAULT}/grant.html`]: vaultPage(`screen(${JSON.stringify(QUESTION[0])});\nawait button(${JSON.stringify(QUESTION[1])}, 700);\nawait later(300);\nto(${JSON.stringify(IN)});`),
};
/** Back from the passkey: the address it came with, and a new handle of what the passkey gave. */
const BACK = `to(new URLSearchParams(location.search).get("return") + "&pk=" + Math.random().toString(36).slice(2));`;
const NOT_A_KEY = vaultPage(`screen("Not a key this passkey makes");\nawait button("Use another passkey");\nto("/passkey.html?do=get&return=" + encodeURIComponent(location.origin + "/grant.html?tried=1"));`);

// ------------------------------------------------------------------ a visitor, and a carrying
let browser;
/** A visitor of a browser whose every request is answered from `pages` (by host and path). `saw`: the presses the vault's pages told of. */
const visitor = async (pages, device = false) => {
    const context = await browser.newContext();
    const saw = [];
    await context.exposeBinding("pressedHere", (_source, what) => void saw.push(JSON.parse(what)));
    await context.route("**/*", (route) => {
        const url = new URL(route.request().url());
        const page = pages[`${url.host}${url.pathname}`];
        const answer = page === undefined ? { status: 404, contentType: "text/plain", body: "no such stand-in page" } : { status: 200, contentType: "text/html; charset=utf-8", body: typeof page === "function" ? page(url) : page };
        return route.fulfill(answer).catch(() => {});
    });
    const page = await context.newPage();
    const p = { context, page, log: [], visited: [], hasPrf: true };
    if (device) Object.assign(p, await equip(p, page, true));
    return { p, context, saw, end: () => context.close().catch(() => {}) };
};
const worded = (presses) => (presses ?? []).map((one) => `"${one.button}" under "${one.heading}" (${one.at})`);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const seconds = (ms) => `${(ms / 1000).toFixed(1)} s`;
/**
 * WHAT `run` WRITES WITH `console.log`, caught: `console.log` is this test's from the first carrying that runs until
 * the last one that runs has ended, and is then given back. Four cases run at a time, so a line is told by whom it
 * was written under: it goes to the carrying that wrote it (`heard`), and a line written under none is printed as it
 * would have been. Gives what `run` gives, and `wrote`: its lines, in order.
 */
const heard = new AsyncLocalStorage();
const printed = console.log;
let listening = 0;
const listened = async (run) => {
    const wrote = [];
    if (listening++ === 0)
        console.log = (...words) => {
            const mine = heard.getStore();
            if (mine) mine.push(words.map(String).join(" "));
            else printed(...words);
        };
    try {
        return { ...(await heard.run(wrote, run)), wrote };
    } finally {
        if (--listening === 0) console.log = printed;
    }
};
/**
 * The visitor goes to `start` and is carried on from there. A carrying that has not ended after `bound` ms is ended
 * here (the visitor's browser is closed under it). `found`: how it ended, and what the pages were pressed for.
 */
const carried = async (v, start, bound, options = {}) => {
    await v.p.page.goto(start);
    const from = v.saw.length;
    const began = Date.now();
    let stopped = false;
    const timer = setTimeout(() => {
        stopped = true;
        void v.end();
    }, bound);
    const ran = await listened(() =>
        carryOn(v.p, NAME, { host: APP, ...options }).then(
            (did) => ({ did }),
            (error) => ({ error }),
        ),
    );
    clearTimeout(timer);
    const ms = Date.now() - began;
    const saw = v.saw.slice(from);
    const times = new Map();
    for (const one of worded(saw)) times.set(one, (times.get(one) ?? 0) + 1);
    const pressed = [...times].map(([what, n]) => `${what} was pressed ${n === 1 ? "once" : `${n} times`}`).join("; ") || "nothing was pressed";
    const how = stopped ? "it did not end, and was ended by this test" : ran.did ? `it came to the app, having done: ${ran.did.join(", ") || "nothing"}` : `it threw: ${ran.error?.message}`;
    return {
        arrived: !stopped && !!ran.did,
        threw: !stopped && !ran.did ? ran.error : undefined,
        did: stopped ? undefined : ran.did,
        saw: worded(saw),
        wrote: ran.wrote,
        found: `${how}; ${pressed} in ${seconds(ms)}`,
    };
};
/** How the one line of a carrying that ends well begins: that it came to the app, by the app's name alone. */
const CAME = "     carried on and came to app: ";
/** What a carrying wrote, for a red line. */
const written = (ran) => ({ wrote: ran.wrote, found: ran.found });
/** What a thrown carrying said, where it said all of `parts` and began as every such end begins. */
const says = (ran, ...parts) => !!ran.threw && ran.threw.message.startsWith(`did not reach ${APP}`) && parts.every((part) => ran.threw.message.includes(part));

// ------------------------------------------------------------------ the cases
const cases = [];
const add = (name, body) => void cases.push({ name, body });
const screenOf = (heading, button, page) => `"${button}" under "${heading}" (${VAULT}/${page})`;

add("a sign-up that ends well, through the vault's window and the vault's question", async (check) => {
    const v = await visitor(SIGN_UP, true);
    try {
        const ran = await carried(v, `https://x-signup.${ROOT}/`, 40000);
        const pressed = [screenOf("Creating your passkey", "Create the passkey", "passkey.html"), screenOf(...QUESTION, "grant.html")];
        check(ran.arrived, "the visitor is carried to the app", ran.found);
        check(same(ran.saw, pressed), "each button of the vault's pages was pressed once, in the road's order", ran.found);
        check(
            !!ran.did && JSON.stringify(ran.did) === '["how","name","to-app","continue"]' && ran.did.length === 4 && Object.keys(ran.did).join() === "0,1,2,3",
            "what it did is as it always was (how, name, to-app, continue), with nothing more that a walk can count or list",
            ran.did ? { did: JSON.stringify(ran.did), length: ran.did.length, keys: Object.keys(ran.did) } : ran.found,
        );
        check(same(worded(ran.did?.pressed), pressed), "`did.pressed` is what the pages were pressed for, in order", ran.did ? { pressed: ran.did.pressed ?? "(none given)" } : ran.found);
        check(ran.wrote.length === 1 && ran.wrote[0].startsWith(CAME), "it writes one line, once, which says that it came to the app, by the app's name alone", written(ran));
        check(
            ran.wrote[0] === `${CAME}did: how, name, to-app, continue; pressed on the vault's page: "Create the passkey" under "Creating your passkey", "${QUESTION[1]}" under "${QUESTION[0]}"`,
            "the line is whole: the things done, then every press in order, each by its button and its heading",
            written(ran),
        );
    } finally {
        await v.end();
    }
});

add("the dead end: a screen whose button leads to the passkey and back to itself, at an address that differs each time", async (check) => {
    const v = await visitor({ [`${VAULT}/grant.html`]: NOT_A_KEY, [`${VAULT}/passkey.html`]: vaultPage(`screen("Checking your passkey");\nawait later(120);\n${BACK}`) });
    try {
        const ran = await carried(v, `https://${VAULT}/grant.html?pk=first`, 10000);
        const screen = screenOf("Not a key this passkey makes", "Use another passkey", "grant.html");
        check(
            says(ran, 'came back to a screen whose button was pressed already: "Not a key this passkey makes", with the button "Use another passkey"', `(${VAULT}/grant.html)`, "It has come 2 times and was pressed once"),
            "it stops at the second showing, and names the screen, its button's words, its page and how often it came",
            ran.found,
        );
        check(same(ran.saw, [screen]), "the button was pressed once", ran.found);
        const error = ran.threw;
        check(
            same(worded(error?.pressed), [screen]) && Array.isArray(error?.did) && error.did.length === 0 && error?.screen?.came === 2 && error.screen.pressed === 1 && error.screen.heading === "Not a key this passkey makes",
            "what it threw carries what was done and pressed, and the screen with how often it came and was pressed, as numbers",
            error ? { did: error.did, pressed: error.pressed, screen: error.screen } : ran.found,
        );
        check(!!ran.threw && same(ran.wrote, []), "it writes no line: what a carrying that stops at a screen did is said in what it throws, and nowhere else", written(ran));
    } finally {
        await v.end();
    }
});

add("a circle of two screens: the first leads to the second, whose press leads back to the first", async (check) => {
    const v = await visitor({ [`${VAULT}/grant.html`]: NOT_A_KEY, [`${VAULT}/passkey.html`]: vaultPage(`screen("Checking your passkey");\nawait button("Use your passkey");\nscreen("Checking your passkey");\nawait later(100);\n${BACK}`) });
    try {
        const ran = await carried(v, `https://${VAULT}/grant.html?pk=first`, 12000);
        check(says(ran, 'came back to a screen whose button was pressed already: "Not a key this passkey makes", with the button "Use another passkey"', "It has come 2 times"), "it stops where the first screen comes back, and names it", ran.found);
        check(same(ran.saw, [screenOf("Not a key this passkey makes", "Use another passkey", "grant.html"), screenOf("Checking your passkey", "Use your passkey", "passkey.html")]), "each of the two was pressed once", ran.found);
    } finally {
        await v.end();
    }
});

add("a screen whose press takes its time, the button still up meanwhile", async (check) => {
    const v = await visitor({ [`${VAULT}/grant.html`]: vaultPage(`screen(${JSON.stringify(QUESTION[0])});\nawait button(${JSON.stringify(QUESTION[1])});\nawait later(2500);\nto(${JSON.stringify(IN)});`), [`${APP}/`]: app });
    try {
        const ran = await carried(v, `https://${VAULT}/grant.html`, 15000);
        check(ran.arrived, "the visitor is carried to the app: the button that is still up is not taken for a second showing", ran.found);
        check(same(ran.saw, [screenOf(...QUESTION, "grant.html")]), "the button was pressed once, however long its press took", ran.found);
    } finally {
        await v.end();
    }
});

add("a screen whose page writes the button's words again while its press takes its time, as the vault's own page does", async (check) => {
    const road = `const render = () => {\n    title.textContent = "Vault";\n    act.textContent = "Unlock with your passkey";\n    act.hidden = false;\n};\nrender();\nact.onclick = async () => {\n    for (let n = 0; n < 16; n++) {\n        await later(150);\n        render();\n    }\n    to(${JSON.stringify(IN)});\n};`;
    const v = await visitor({ [`${VAULT}/`]: vaultPage(road), [`${APP}/`]: app });
    try {
        const ran = await carried(v, `https://${VAULT}/?account=${NAME}`, 15000);
        check(ran.arrived, "the visitor is carried to the app: words written again on a button that was never taken away are not a second showing", ran.found);
        check(same(ran.saw, [`"Unlock with your passkey" under "Vault" (${VAULT}/)`]), "the button was pressed once", ran.found);
    } finally {
        await v.end();
    }
});

add('a screen that is taken away and put up again in the same document, faster than a look ("Try again")', async (check) => {
    const v = await visitor({ [`${VAULT}/passkey.html`]: vaultPage(`for (;;) {\n    screen("The account was not created");\n    await button("Try again");\n    screen("Creating your account");\n    await later(60);\n}`) });
    try {
        const ran = await carried(v, `https://${VAULT}/passkey.html?do=create`, 10000);
        check(says(ran, 'came back to a screen whose button was pressed already: "The account was not created", with the button "Try again"', `(${VAULT}/passkey.html)`, "It has come 2 times and was pressed once"), "it stops at the second showing, and names it", ran.found);
        check(same(ran.saw, [screenOf("The account was not created", "Try again", "passkey.html")]), "the button was pressed once", ran.found);
    } finally {
        await v.end();
    }
});

add("screens that share words: the same button under another heading, the same heading with another button, the same heading and button on another page", async (check) => {
    const first = `screen("Open your vault");\nawait button("Use your passkey");\nscreen("The vault was not opened");\nawait button("Use your passkey");\nscreen("The vault was not opened");\nawait button("Back");\nto("/grant.html");`;
    const v = await visitor({ [`${VAULT}/passkey.html`]: vaultPage(first), [`${VAULT}/grant.html`]: vaultPage(`screen("The vault was not opened");\nawait button("Back");\nto(${JSON.stringify(IN)});`), [`${APP}/`]: app });
    try {
        const ran = await carried(v, `https://${VAULT}/passkey.html?do=vault`, 20000);
        const pressed = [
            screenOf("Open your vault", "Use your passkey", "passkey.html"),
            screenOf("The vault was not opened", "Use your passkey", "passkey.html"),
            screenOf("The vault was not opened", "Back", "passkey.html"),
            screenOf("The vault was not opened", "Back", "grant.html"),
        ];
        check(ran.arrived, "the visitor is carried to the app: none of the four is taken for another of them", ran.found);
        check(same(ran.saw, pressed), "each of the four was pressed once, in order", ran.found);
        check(same(worded(ran.did?.pressed), pressed), "`did.pressed` names the four, each by its page, its heading and its button's words", ran.did ? { pressed: ran.did.pressed ?? "(none given)" } : ran.found);
    } finally {
        await v.end();
    }
});

add("a screen that went before its button could be pressed (it was not active), and comes again after another screen", async (check) => {
    const road = `const n = new URLSearchParams(location.search).get("n");
if (n === "1") {
    screen(${JSON.stringify(QUESTION[0])});
    void button(${JSON.stringify(QUESTION[1])}, Infinity);
    await later(1500);
    to("/grant.html?n=2");
} else if (n === "2") {
    screen("Your passkey is needed");
    await button("Use your passkey");
    await later(900);
    to("/grant.html?n=3");
} else {
    screen(${JSON.stringify(QUESTION[0])});
    await button(${JSON.stringify(QUESTION[1])}, 300);
    to(${JSON.stringify(IN)});
}`;
    const v = await visitor({ [`${VAULT}/grant.html`]: vaultPage(road), [`${APP}/`]: app });
    try {
        const ran = await carried(v, `https://${VAULT}/grant.html?n=1`, 20000);
        const pressed = [screenOf("Your passkey is needed", "Use your passkey", "grant.html"), screenOf(...QUESTION, "grant.html")];
        check(ran.arrived, "the visitor is carried to the app: a screen that was never pressed is pressed when it comes again", ran.found);
        check(same(ran.saw, pressed), "the press that could not be made was not made on the screen that came in its place: each of the two was pressed once", ran.found);
        check(same(worded(ran.did?.pressed), pressed), "`did.pressed` has the presses that were made, and no press that was not", ran.did ? { pressed: ran.did.pressed ?? "(none given)" } : ran.found);
    } finally {
        await v.end();
    }
});

add("a button that is never active: what is said at the limit", async (check) => {
    const v = await visitor({ [`${VAULT}/grant.html`]: vaultPage(`screen(${JSON.stringify(QUESTION[0])});\nvoid button(${JSON.stringify(QUESTION[1])}, Infinity);\nawait never;`) });
    try {
        const ran = await carried(v, `https://${VAULT}/grant.html`, 20000, { limit: 3000 });
        check(
            ran.threw?.message === `did not reach ${APP}: the vault's page still shows "${QUESTION[0]}", with the button "${QUESTION[1]}" (${VAULT}/grant.html), which could not be pressed; did: nothing; pressed on the vault's page: nothing`,
            "it ends at its limit and says which screen is still up, and that its button could not be pressed",
            ran.found,
        );
        check(same(ran.saw, []) && same(ran.threw?.pressed, []), "no press was made, and none is given as made", ran.threw ? { told: ran.saw, pressed: ran.threw.pressed ?? "(none given)" } : ran.found);
    } finally {
        await v.end();
    }
});

add("a screen that stays after its press: what is said at the limit", async (check) => {
    const v = await visitor({ [`${VAULT}/passkey.html`]: vaultPage(`screen("Opening your vault");\nawait button("Use your passkey");\nawait never;`) });
    try {
        const ran = await carried(v, `https://${VAULT}/passkey.html?do=vault`, 10000, { limit: 2500 });
        check(
            ran.threw?.message ===
                `did not reach ${APP}: the vault's page still shows "Opening your vault", with the button "Use your passkey" (${VAULT}/passkey.html), which was pressed once and is not pressed again; did: nothing; pressed on the vault's page: "Use your passkey" under "Opening your vault"`,
            "it ends at its limit and says which screen is still up, and that it was pressed once",
            ran.found,
        );
        check(same(ran.saw, [screenOf("Opening your vault", "Use your passkey", "passkey.html")]), "the button was pressed once", ran.found);
        check(!!ran.threw && same(ran.wrote, []), "it writes no line: what a carrying that ends at its limit did is said in what it throws, and nowhere else", written(ran));
    } finally {
        await v.end();
    }
});

add("a press that leads to a page where nothing is to be done: what is said at the limit", async (check) => {
    const v = await visitor({ [`${VAULT}/grant.html`]: vaultPage(`screen(${JSON.stringify(QUESTION[0])});\nawait button(${JSON.stringify(QUESTION[1])});\nto("https://home.${ROOT}/");`), [`home.${ROOT}/`]: plain("Home") });
    try {
        // (The limit leaves the press and the way to the other page their time.)
        const ran = await carried(v, `https://${VAULT}/grant.html`, 15000, { limit: 4000 });
        check(
            ran.threw?.message === `did not reach ${APP}; did: nothing; pressed on the vault's page: "${QUESTION[1]}" under "${QUESTION[0]}"`,
            "it ends at its limit with what was pressed on the way, and says of no screen that it is still up",
            ran.found,
        );
    } finally {
        await v.end();
    }
});

add("two carryings of one visitor, one after the other, each meeting the same screen once", async (check) => {
    const v = await visitor({ [`${VAULT}/grant.html`]: vaultPage(question), [`${APP}/`]: app });
    try {
        const pressed = [screenOf(...QUESTION, "grant.html")];
        const first = await carried(v, `https://${VAULT}/grant.html`, 15000);
        const found = (ran) => `${ran.found}; did.pressed: ${JSON.stringify(ran.did?.pressed ?? "(none given)")}`;
        check(first.arrived && same(first.saw, pressed) && same(worded(first.did?.pressed), pressed), "the first is carried to the app, with one press", found(first));
        if (!first.arrived) return;
        const second = await carried(v, `https://${VAULT}/grant.html`, 15000);
        check(second.arrived && same(second.saw, pressed) && same(worded(second.did?.pressed), pressed), "so is the second: the screen is not its second showing, and what it pressed is its own", found(second));
    } finally {
        await v.end();
    }
});

// ------------------------------------------------------------------ run
try {
    browser = await chromium.launch({ headless: true, ...(process.env.CHROME ? { executablePath: process.env.CHROME } : {}) });
} catch (error) {
    console.error(`NOT RUN: the browser could not be started: ${String(error?.message ?? error).split("\n")[0]}`);
    process.exit(2);
}
for (const [signal, number] of [["SIGINT", 2], ["SIGTERM", 15], ["SIGHUP", 1]])
    process.on(signal, () => {
        void browser.close().finally(() => process.exit(128 + number));
    });

const lines = cases.map(() => []);
const queue = [...cases.entries()];
const worker = async () => {
    for (let next = queue.shift(); next; next = queue.shift()) {
        const [at, one] = next;
        const label = `${at + 1}. ${one.name}`;
        const check = (ok, what, found) =>
            void lines[at].push(ok ? `ok   ${label}: ${what}` : `FAIL ${label}: ${what}\n        found: ${typeof found === "string" ? found : JSON.stringify(found)}`);
        // (A case that throws is red, and the next one is run.)
        await Promise.resolve()
            .then(() => one.body(check))
            .catch((error) => check(false, "the case ran to its end", String(error?.stack ?? error)));
    }
};
try {
    await Promise.all(Array.from({ length: 4 }, worker));
} finally {
    await browser.close().catch(() => {});
}
for (const line of lines.flat()) console.log(line);
const bad = lines.flat().filter((line) => line.startsWith("FAIL ")).length;
console.log(bad ? `\n${bad} RED` : `\nall ok (${cases.length} cases)`);
process.exit(bad ? 1 : 0);
