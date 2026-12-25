// "AN APP MAY ASK A PERSON ABOUT ANY HTTPS SERVER", WALKED ON A NODE, AGAINST THE REAL SUPERVISOR AND A REAL SERVER
// (the rule: packages/user/Supervisor/OUTSIDE-HOSTS.md; the question: ../src/main.ts `askHost`, ../src/hosts-core.ts,
// ../src/hosts-list-core.ts). What hosts-list-mock.mjs and approvals-mock.mjs show on sample data, shown here where
// a real app's page asks, the supervisor keeps the line, the app's plugin makes the request and a server hears it.
// One engine a run (ENGINE=chromium|webkit), one person with a browser profile and a passkey, who enters by the
// network's front page and does everything from Home; and one visitor, who has signed in nowhere.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with NO test flag, every visitor
// signs in, sign-up open). What a person is, how a press is made and what is counted are that folder's
// (walk-lib.mjs, press.mjs). It must have this tree's Home, Supervisor and CommonApi.
//
// THE APP THAT ASKS is this folder's outside-app: an account of its own (`outwalk1`, "Outside Walk"), a page and a
// client plugin with one method (`outside`: the host's `host::outside`, a GET). It has no service and is no part of
// any build. Its plugin is built before a run:
//     cargo build --release --offline --locked --target wasm32-unknown-unknown --manifest-path outside-app/plugin/Cargo.toml --target-dir <dir>
//         (its outside_walk_plugin.wasm is copied to outside-app/dist/client/client-plugin.wasm)
// THE WALK PACKS THE APP ITSELF (its files as they are, in the package's places, by the tree's own pack_psi.py) and
// has the keeper's command line install it (chain-ask.mjs: the producer's account, for the install and nothing
// else). The app lists itself in the App Store and answers nobody's sign-in (a visitor is shown its page).
//
// THE SERVER OUTSIDE THE NETWORK, and the walk's way to it, are ./outside-hosts-server.mjs: https only, on this
// machine, under a name that is no name of the chain's, on TWO ports; it writes down every request it gets and
// answers as openly as a server can, so what is stopped was stopped by the network's own client. NO NAME SERVER IS
// ASKED: Chromium is told that name is this machine, as it is told the chain's; Playwright's WebKit goes through a
// CONNECT-only proxy of this walk's own, which passes the chain's names and the server's and refuses every other.
// The browser HOLDS A COOKIE for the server's name, so "no cookie was sent" says something.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"). S is the server at its first port, S2 the same name at
// its second, S0 the name with no port, W a name under it at the first port, P another name under it, which the
// person refuses first and allows in the end (no request is ever made to it):
//    1  the person signs up by passkey from the front page and is in Home
//    2  they add the app in the App Store's list ("Add": one transaction, no passkey prompt) and open it by its icon.
//       NEVER ASKED: the plugin's request to S is refused (`not-allowed`) and the server hears nothing
//    3  NO PRESS BEHIND IT: the page asks about S by itself, once the browser says no press is in force: no question
//       of Home's, answered no ("no-press")
//    4  NOT A NAME: an address in numbers, the same with a port, one label, an address with its scheme, a host with
//       a path, each asked on a press: no question; the first is answered no, the others refused in Home's words
//    5  ONE HOST: a press on "Ask Home" for S: Home's question is in the window, names the app and the host WITH ITS
//       PORT and says what allowing means. "Allow" (pressed once it takes a press): the app is answered yes, with no
//       transaction and no passkey prompt. "Contact it": the page shows the server's own answer, and the server
//       heard exactly that one request, at S's port, with no cookie and no Authorization
//    6  THE LINE IS FOR THAT HOST AND PORT ONLY: the plugin's requests to S0 and to S2 are refused (`not-allowed`),
//       and the server hears nothing more
//    7  WHAT THE ALLOWANCE DOES NOT OPEN: the page's OWN request to S fails by the page's policy (the browser says
//       which rule) and the server hears nothing; the page's OWN "add this host" for S2, sent to every window of the
//       tab it can name, is answered by none, and the plugin's request to S2 is refused as before
//    8  SETTINGS, section Apps: S is listed in the note's words, alone; "Remove" takes it away; back in the app the
//       plugin's request to S is refused again and the server hears nothing
//    9  "DON'T ALLOW" for S2: the app is answered no. THE REFUSAL IS A LINE OF THE SUPERVISOR'S OWN LIST, ON THIS
//       DEVICE: read in the supervisor's frame, the person's list has that line, refused, and another account's has
//       nothing. It allows nothing (the plugin's request is refused in the words of a host with no line, the second
//       port has heard nothing at all), and it is kept: asked again on a press, after the dock's hold, no question
//       is put ("refused-before"). NO TRANSACTION: none by the answer, and none by the end of the step, seconds later
//   10  A LIST (S, W, S0): ONE sheet, a row and a tick for each (S is asked about although S2 was refused: a refusal
//       is for exactly its host and port). S0 unticked, "Allow": yes, yes, no, and the supervisor's list has S and W
//       allowed, S0 and S2 refused. In the moment after that answer a press on "Ask Home" for P puts no question and
//       is answered no, and for S is answered yes. The plugin reaches S and W; S0 is refused. After the hold the same
//       press for P puts the question ("Don't allow"). No transaction by the end of the step
//   11  Settings again, as the tab is (it was drawn in step 8, before any of these was written): the two lines, and
//       the three hosts asked and not allowed, each in its row's words
//   12  A REFUSAL IS TAKEN BACK AS A LINE IS: "Remove" on P's row under "Asked and not allowed": the row is gone at
//       once and the supervisor's list has no line for P. Back in the app, "Ask Home" for P on a press PUTS THE
//       QUESTION AGAIN. "Allow" in the bar, this time: answered yes, and Settings, opened again with no load between,
//       lists P under "May contact these hosts". No transaction in all of it
//   13  the same after the tab is loaded anew: three lines and two refusals, read from the supervisor's list
//   14  NOBODY SIGNED IN: a visitor, at the app's address in Home: "Ask Home" is refused in Home's words, no
//       question; the plugin's request is refused by the host ("not-signed-in"), and the server hears nothing
//   15  every passkey prompt, every transaction and every question of Home the person met, counted: the sign-up's
//       prompts and no other; AFTER THE SIGN-UP ONE TRANSACTION, the App Store's "Add", and no other (no answer to a
//       question about a host is one, "Don't allow" and the taking back of it no more than "Allow"); the four
//       questions in the bar and the one sheet and no other; every press where the thing is drawn; no request for a
//       name that is neither the chain's nor an allowed host's
//
// NOTHING IS PRESSED FOR ASSURANCE, and nothing waits a fixed time: every wait is for something a page shows, with a
// bound. Two waits are for the clock itself, because the rule walked is one of time: the browser's own word that no
// press is in force any more (step 3; the app's page waits, and says so on the console, and the walk asks no page
// anything meanwhile: a question of the walk's to a page counts as a press there), and the dock's hold after an
// answer (steps 9, 10 and 12).
//
// A CHECK STANDS HERE ONLY IF A PLANTED FAULT WAS SEEN TO TURN IT RED. The faults, each planted in a copy of the
// built pages (never in a file of the tree) and installed for one run, or in this walk's text in memory, and the
// line each turned red (Chromium, 1280 by 800):
//     the supervisor does not look at its list: every host is allowed          2 (the server answered, never asked)
//     an ask counts as pressed whether a press is in force or not              3 (Home put its question) and 14
//     what is not a host's name is not refused before the look-up              4
//     the question shows the host without its port                             5 (the question's words) and 14
//     "Allow" has the supervisor write the name alone, without the port        5 (the plugin's request: not-allowed)
//     "Allow" asks for the passkey                                             5 (its cost) and 14
//     the supervisor's request is sent with the browser's credentials          5 (the server read the cookie)
//     the server answers without the header that lets a page read it           5 (the answer on the page; walk's text)
//     the supervisor matches a line by the host's name, whatever the port      6 and 14 (requests left for both)
//     the app's own page policy opened to https (walk's text)                  7 (the server answered the page)
//     the supervisor's frame and its dock check take a message of any window   7 (the "add" was answered; it was
//                                                                              still refused, "not-this-app", by a
//                                                                              third check, and no line was written)
//     "Remove" in Settings leaves the line                                     8
//     the hold after an answer is not kept                                     10 (the question came) and 15
//     the sheet's "Allow" writes a line for every row, ticked or not           10 (answered yes, yes, yes)
//     an ask is taken with nobody signed in                                    14 (answered no, not refused)
//     the app's own page policy lets it frame nothing (walk's text)            14 (the plugin's request: no answer)
// and one that only Playwright's WebKit shows (1280 by 800; Chromium walks it green):
//     the supervisor's frame for outside requests answers its parent from      5 and 10 (the server heard the request;
//     window to window, not on a port of its own                               the page: "did not answer in time")
// "DON'T ALLOW" IS A LINE OF THE SUPERVISOR'S LIST. The faults of that, each seen as the walk stands now (the lines
// above were seen at the steps' numbers of before, which are these but for 13 to 15, then 12 to 14):
//     AS IT WAS: "Don't allow" is kept in the account's settings (the          9 (no refused line at the supervisor),
//     pages of the commit before, the whole walk)                              10, 11, 12, 13 and 15 (three after the
//                                                                              sign-up, not one)
//     the bar's "Don't allow" is ALSO written to the account's settings        9 (one transaction) and 15 (two)
//     the sheet's unticked row is ALSO written to the account's settings       10 (one transaction) and 15 (two)
//     the bar's "Don't allow" is not sent to the supervisor                    9 (no refused line at the supervisor)
//     the supervisor answers ok to a refusal and writes nothing                9 (the same)
//     the supervisor lets a request through by a refused line                  9 (the server heard the request) and 15
//     the supervisor lists a refusal for every account of the browser          9 (another account's list has it)
//     a refused line is not read: the host is asked about again                9 (Home put its question again) and 15
//     the sheet's unticked row is not written refused                          10 (the supervisor's list) and 11
//     Home keeps nothing of a line it had written, allowed or refused:         11 (no line of the two and no refusal:
//     Settings shows what it read before                                       neither head is there) and 12
//     Home keeps nothing of a line the bar's "Allow" had written               12 (Settings does not list it)
//     after "Remove" on a refused row Home goes on showing the row             12 (still listed) and, after it, 13
//     the supervisor takes an allowed line away and leaves a refused one       12 (the supervisor's list has it)
//     Home ALSO keeps a refusal in a place of its own and answers by it        12 (asked again: no question,
//                                                                              "refused-before"), and after it 13, 15
// NOT TURNED RED BY A PLANT OF ITS OWN: step 5's "no Authorization" (no page of the network's sets one; held with
// the cookie's check), and the ORIGIN the server reads, which is said in step 5's line and held to the
// supervisor's: it is the browser's own writing, and no fault of a page can change it. Step 13 holds what 8 to 12
// wrote, read again after a load: no plant of its own.
//
// THE CHAIN MUST HAVE THE HOSTS PACKAGE: Home reads the registry of hosts through that app's plugin before any
// question, and refuses every ask where it cannot ("failed: the list of hosts could not be read").
//
// NOT WALKED HERE, and why:
//   - a host whose name the Hosts registry knows (the sentences "Registered as a host by ..."), the person's own
//     host for files, a list of more than eight, a list with a host twice: hosts-list-mock.mjs and approvals-mock.mjs
//     show what Home draws for each on sample data
//   - a POST with a body, a redirect, an answer too large, a request that takes too long: the host's own tests
//   - a second device: the list is this device's and this browser's, what was refused as much as what was allowed
//   - TWO PEOPLE IN ONE BROWSER: that one person's refusal is not another's is read here from the supervisor's
//     list under another account's NAME (step 9); nobody else signs in to this browser profile
//   - a line written or taken back in ANOTHER TAB of the same person: the supervisor's store tells no other tab of
//     it, and Settings shows it at its next read (../src/hosts-lines.ts)
//   - the sixteen-line limit, and the sixteen refusals kept; the sheet closed by its × or by Escape; two apps
//     asking at once; a list the supervisor cannot give (nobody is asked then: ../src/hosts-core.test.ts)
//   - a real finger, real Safari (Playwright's WebKit is not Safari), the terminal's side (clpsi)
//
//   [ENGINE=webkit] [VIEW=390x844] [NAME_KIND=hashed] [STOP=<step>] [ONLY=<step>,<step>] [GO_ON=1] [APP_INSTALL=0] node outside-hosts-node.mjs
//   [OUTSIDE_NAME=<name>] [OUTSIDE_PORTS=<port>,<port>] [WALK_PROXY_PORT=<port>] [WALK_RUN=<a folder to make the run folder in>]
//
// ENGINE: chromium unless webkit (run the press probe first there). VIEW: 1280x800 unless given. NAME_KIND: the
// person's name is readable, or one that is stored hashed (Tokens ui/e2e/names.mjs). ONLY: those steps and step 1
// (for a fault's run: 2 opens the app, 8 needs 5, 10 needs 8 and 9, 11 and 12 need 10, 13 needs 12). It makes
// one account on the chain and installs the app; it changes nothing else there. ITS RUN FOLDER (the server's key and
// certificate, the packed app) is made under the system's temporary folder, or WALK_RUN, and REMOVED WHEN THE WALK
// ENDS, however it ends; its server and its proxy are this process's and end with it. A failure's pictures go to the
// keeper's run folder, as every walk's of that library do.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { HOST, PORT, ROOT, handOff } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { ENGINE, HOME, T, WWW, accountMenu, check, closeBrowser, costs, counted, counts, frameOf, homeState, inView, note, notes, outcomeOf, person, press, red, reds, signUp, since, step, tally, until } from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { icon, screensOf } from "./launcher-steps.mjs";
import { startConnectProxy, startOutside } from "./outside-hosts-server.mjs";

// ------------------------------------------------------------------ what the walk is given, and what it expects
const APP = "outwalk1";
const STORE = "appstore";
const LISTED = "Outside Walk";
const NAMED = `@${APP} ("${LISTED}")`;
const NAME = process.env.OUTSIDE_NAME ?? "outside-walk.lvh.me";
const PORTS = (process.env.OUTSIDE_PORTS ?? "8653,8655").split(",").map(Number);
const PROXY_PORT = Number(process.env.WALK_PROXY_PORT ?? 8611);
const [WIDE, HIGH] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const HASHED = process.env.NAME_KIND === "hashed";
const [S, S2, S0, W, P] = [`${NAME}:${PORTS[0]}`, `${NAME}:${PORTS[1]}`, NAME, `www.${NAME}:${PORTS[0]}`, `hold.${NAME}:${PORTS[0]}`];
const SUPERVISOR = `https://supervisor.${ROOT}`;
/** Home's own words (../src/outside.ts, ../src/approvals.ts), WRITTEN HERE ON THEIR OWN. */
const MEANS = "The app can send that host anything it knows about you here. The host learns which network you came from and sees your network address.";
const MEANS_EACH = "The app can send each server you allow anything it knows about you here. Each learns which network you came from and sees your network address.";
const KEPT = "This is for this device and browser. You can take it back in Settings.";
const NOBODY = "Nobody here vouches for it.";
const ANSWERS = [["host-yes", "Allow"], ["host-no", "Don't allow"]]; // prettier-ignore
/** The supervisor's words for a host that has no line, and for a message its frame does not take (Supervisor ui/src/host). */
const NO_LINE = "it is not on your list of outside hosts";
const NOT_ITS_PAGE = "a message from a window that is not this frame's page was refused";
/** The dock's hold after an answer (../src/hosts-core.ts `ANSWER_HOLD_MS`), and the part of it the walk must still be inside to show it. */
const HOLD_MS = 5500;
const INSIDE_MS = 4500;
/** For what comes at once or not at all: not the minute a page's load may take. */
const SOON = 20000;
/** The app's own page policy, as it is packed (outside-app/site-settings/_csp). */
const policy = (text) => text;

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const sameSet = (a, b) => same([...a].sort(), [...b].sort());
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
const only = process.env.ONLY?.split(",").map(Number);
/** Whether step `n` is part of this run. (Step 1 always is.) */
const runs = (n) => (only ? only.includes(n) : stopAt >= n);
const HERE = path.dirname(fileURLToPath(import.meta.url));
const FIXTURE = path.join(HERE, "outside-app");
const KEEPER_TOOLS = path.join(HERE, "../../../../system/MultiAuth/ui/e2e");
const PACKER = path.join(HERE, "../../../../../libraries/psibase/sdk/pack_psi.py");

// ------------------------------------------------------------------ the run folder, the server, the proxy, the app
const RUN_PREFIX = "outside-hosts-walk-";
const run = fs.mkdtempSync(path.join(process.env.WALK_RUN ?? os.tmpdir(), RUN_PREFIX));
/** The run folder goes, however the walk ends: the one this process made, and nothing else. */
const removeRun = () => {
    if (path.basename(run).startsWith(RUN_PREFIX)) fs.rmSync(run, { recursive: true, force: true });
};
process.on("exit", removeRun);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(130));

/** The app, packed as a package of files: its page, its policy, its listing, its plugin; and the two actions of its account after the install. */
const packApp = () => {
    const wasm = path.join(FIXTURE, "dist/client/client-plugin.wasm");
    check(fs.existsSync(wasm), "the app's plugin is not built: there is no outside-app/dist/client/client-plugin.wasm (the top of this file says how it is built)");
    const stage = path.join(run, "package");
    const site = path.join(stage, "site", APP);
    for (const dir of [path.join(site, "client"), path.join(site, "appstore"), path.join(stage, "script")]) fs.mkdirSync(dir, { recursive: true });
    const put = (at, to) => fs.copyFileSync(path.join(FIXTURE, at), path.join(stage, to));
    put("package/meta.json", "meta.json");
    put("package/postinstall.json", "script/postinstall.json");
    for (const file of ["index.html", "page.js", "style.css"]) put(`site/${file}`, `site/${APP}/${file}`);
    put("listing/profile.json", `site/${APP}/profile.json`);
    put("listing/appstore/listing.md", `site/${APP}/appstore/listing.md`);
    fs.copyFileSync(wasm, path.join(site, "client/client-plugin.wasm"));
    fs.writeFileSync(path.join(site, "_csp"), policy(fs.readFileSync(path.join(FIXTURE, "site-settings/_csp"), "utf8")));
    const psi = path.join(run, "OutsideWalk.psi");
    execFileSync("python3", ["-I", PACKER, psi, stage, "meta.json", "script", "site"], { cwd: stage, stdio: "pipe" });
    return psi;
};
/** The keeper's command line installs a package (as the producer's account: for the install and nothing else). */
const install = (psi) => {
    const done = spawnSync(process.execPath, ["chain-ask.mjs", "install", psi, "--reinstall"], { cwd: KEEPER_TOOLS, encoding: "utf8", timeout: 300000 });
    const said = `${done.stdout ?? ""}${done.stderr ?? ""}`.trim();
    check(done.status === 0 && said.split("\n").pop().trim() === "Ok", `the app was not installed (exit ${done.status}): ${said.slice(-600)}`);
};

// ------------------------------------------------------------------ the browser is told where the server is
const pw = createRequire(path.join(handOff().playwright, "/"))("playwright-core");
/**
 * THE LIBRARY'S BROWSER, WITH THE SERVER ADDED TO WHAT IT IS TOLD (walk-lib.mjs `launch` is not changed: what it
 * hands the engine is added to on the way). Chromium: the server's name is this machine too, and its certificate's
 * key is one it accepts, beside the chain's. WebKit: every window goes through this walk's own proxy.
 */
const tellBrowser = (server, proxy) => {
    const chromium = pw.chromium.launch.bind(pw.chromium);
    pw.chromium.launch = (options) => {
        const [PINNED, RULES, ELSE] = ["--ignore-certificate-errors-spki-list=", "--host-resolver-rules=", "MAP * ~NOTFOUND"];
        const args = options.args.map((arg) => (arg.startsWith(PINNED) ? `${arg},${server.spki}` : arg.startsWith(RULES) ? arg.replace(ELSE, `MAP ${NAME} 127.0.0.1, MAP *.${NAME} 127.0.0.1, ${ELSE}`) : arg));
        check(args.filter((arg, n) => arg !== options.args[n]).length === 2, "the library starts Chromium in another way than this walk knows: the server's name and key could not be added");
        return chromium({ ...options, args });
    };
    const webkit = pw.webkit.launch.bind(pw.webkit);
    pw.webkit.launch = async (options) => {
        const browser = await webkit(options);
        const context = browser.newContext.bind(browser);
        browser.newContext = (given) => context({ ...given, proxy: { server: `http://127.0.0.1:${proxy.port}` } });
        return browser;
    };
};

// ------------------------------------------------------------------ what a page shows, read as a person reads it
/** The app's page: its last answer and what was asked, what it was pressed for and has no answer to yet (`busy`), the browser's word on a request its policy stopped, what answered its own "add", and what the dock said to it about hosts, as it came. */
const outNow = (frame) =>
    frame.evaluate(() => {
        const out = document.getElementById("out"), under = document.getElementById("out-words"), root = document.documentElement; // prettier-ignore
        return { n: Number(out.dataset.n), what: out.dataset.what, state: out.dataset.state, busy: out.dataset.busy ?? "", text: out.textContent, words: under.hidden ? "" : under.textContent, host: out.dataset.host ?? "", path: out.dataset.path ?? "", status: out.dataset.status ?? "", kind: out.dataset.kind ?? "", sent: out.dataset.sent ?? "", blocked: root.dataset.blocked ?? "", blocks: Number(root.dataset.blocks ?? 0), replies: root.dataset.replies ?? "", said: [...(window.__hostSaid ?? [])] };
    });
/** Home's question about one host, if it is in the bar: its sentence, what it sets in bold (the app, the host), what allowing means, its answers. */
const barNow = (page) =>
    page.evaluate(() => {
        const bar = document.getElementById("bar"), ask = document.getElementById("host-ask"); // prettier-ignore
        if (!bar || bar.hidden || !ask) return null;
        const means = ask.querySelector("#host-means");
        return {
            sentence: [...ask.childNodes].filter((node) => node !== means).map((node) => node.textContent).join(""),
            bold: [...ask.querySelectorAll(":scope > b")].map((b) => b.textContent),
            means: means?.textContent ?? "",
            answers: [...bar.querySelectorAll("button")].map((b) => [b.dataset.do ?? "", b.textContent.trim()]),
            held: [...bar.querySelectorAll("button")].map((b) => b.disabled),
        };
    });
/** Home's question about a list, if its sheet is up: how many sheets, every word of it, its rows with their ticks. */
const sheetNow = (page) =>
    page.evaluate(() => {
        const all = document.querySelectorAll("#hosts-ask");
        const sheet = all[0];
        if (!sheet) return null;
        const text = (id) => sheet.querySelector(`#${id}`)?.textContent ?? null;
        return {
            sheets: all.length,
            title: text("hosts-ask-title"),
            outside: text("hosts-ask-outside"),
            means: text("hosts-ask-means"),
            rows: [...sheet.querySelectorAll("#hosts-ask-rows li")].map((row) => ({ host: row.querySelector(".hosts-host")?.textContent ?? "", known: row.querySelector(".hosts-known")?.textContent ?? "", ticked: row.querySelector("input[type=checkbox]")?.checked ?? null })),
            answers: ["hosts-ask-allow", "hosts-ask-deny"].map((id) => [text(id)?.trim() ?? "", sheet.querySelector(`#${id}`)?.disabled ?? null, getComputedStyle(sheet.querySelector(`#${id}`)).opacity]),
        };
    });
/** Settings, section Apps: the heads drawn, each line of "may contact" and each host asked and not allowed, as their rows say them. */
const settingsNow = (page) =>
    page.evaluate(() => {
        const settings = document.getElementById("settings");
        if (!settings || settings.hidden) return null;
        const rows = (does) =>
            [...settings.querySelectorAll(`button[data-do="${does}"]`)].map((row) => ({ app: row.dataset.app ?? "", host: row.dataset.host ?? row.dataset.domain ?? "", shown: row.querySelector(":scope > div")?.firstChild?.textContent ?? "", under: row.querySelector(":scope > div > small")?.textContent ?? "", press: row.querySelector(":scope > span.dim")?.textContent ?? "", called: row.getAttribute("aria-label") ?? "" }));
        return { heads: [...settings.querySelectorAll("h3.st-group")].map((head) => head.textContent.trim()), lines: rows("host-remove"), refused: rows("host-forget") };
    });

/**
 * A THING IS SCROLLED TO AS A PERSON SCROLLS (a wheel, over what the window shows of the thing's own document) until
 * it is whole in the window. NOTHING IS CHECKED OF IT HERE: a thing that did not come into sight is said by the press
 * that follows (the library's `press`: "NOT IN THE WINDOW").
 */
const intoSight = async (page, scope, selector) => {
    const thing = scope.locator(selector).first();
    for (let n = 0; n < 12; n += 1) {
        const box = await thing.boundingBox().catch(() => null);
        if (!box) return;
        const view = page.viewportSize();
        const shown = (scope === page ? await page.locator("#stage").boundingBox().catch(() => null) : await (await scope.frameElement()).boundingBox().catch(() => null)) ?? { y: 0, height: view.height };
        const [top, bottom] = [Math.max(shown.y, 0), Math.min(shown.y + shown.height, view.height)];
        if (box.y >= top && box.y + box.height <= bottom) return;
        await page.mouse.move(Math.min(Math.max(box.x + box.width / 2, 1), view.width - 1), (top + bottom) / 2);
        await page.mouse.wheel(0, box.y + box.height / 2 - (top + bottom) / 2);
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    }
};

let server, proxy, one, visitor;
/** Every question of Home's a person met, in the order met (said by Home's own page as it draws one), and the ones the walk expected. */
const expected = [];
let promptsOfSignUp, pushesOfSignUp;
try {
    const USER = HASHED ? hashedName("ow7") : readableName("ow7");
    console.log(`the walk: ${ENGINE} ${WIDE}x${HIGH}; ${kindOf(USER)}; at ${HOME}; the app is ${APP}; the server outside is ${S} and ${S2}`);

    // ---- 0. the server, the proxy (WebKit), the app on the chain
    server = await startOutside({ name: NAME, ports: PORTS, dir: run });
    if (ENGINE === "webkit") proxy = await startConnectProxy({ port: PROXY_PORT, passes: [{ name: HOST, port: PORT }, ...PORTS.map((port) => ({ name: NAME, port }))] });
    tellBrowser(server, proxy);
    if (process.env.APP_INSTALL !== "0") {
        const began = Date.now();
        install(packApp());
        console.log(`     the app ${APP} is packed and installed on the chain (${((Date.now() - began) / 1000).toFixed(1)} s)`);
    }
    /** Since `mark`: what the server heard. */
    const heard = (mark) => server.record.slice(mark);
    const heardSaid = (list) => (list.length ? list.map((r) => `${r.method} ${r.host}${r.url} at ${r.port}`).join(", ") : "nothing");

    // ---- a person, with what the walk reads of their pages
    /** The library's person, and beside it: Home's page says each question it draws (to `met`); every framed page keeps what the dock told it about hosts; the browser holds a cookie for the server. */
    const someone = async (label) => {
        const p = await person(label, { width: WIDE, height: HIGH });
        p.met = [];
        p.later = [];
        await p.context.exposeBinding("__walkMet", (_, what) => void p.met.push(String(what)));
        await p.context.addInitScript(() => {
            window.addEventListener("message", (event) => {
                const said = event.data;
                if (said && typeof said === "object" && typeof said.type === "string" && said.type.startsWith("host-")) (window.__hostSaid ??= []).push({ type: said.type, allowed: said.allowed ?? null, why: said.why ?? null, reason: said.reason ?? null });
            });
            if (window.top !== window) return;
            let was = "";
            const look = () => {
                const bar = document.getElementById("bar"), ask = document.getElementById("host-ask"), sheet = document.getElementById("hosts-ask"); // prettier-ignore
                const now = sheet
                    ? `sheet ${[...sheet.querySelectorAll(".hosts-host")].map((host) => host.textContent).join(",")}`
                    : bar && !bar.hidden && ask
                      ? `bar ${ask.querySelectorAll(":scope > b")[1]?.textContent ?? ""}`
                      : document.getElementById("bg-ask")
                        ? "another sheet (background transactions)"
                        : bar && !bar.hidden && bar.querySelector("button")
                          ? `another question in the bar: ${bar.textContent.trim().slice(0, 100)}`
                          : "";
                if (now === was) return;
                was = now;
                if (now) window.__walkMet?.(now);
            };
            new MutationObserver(look).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["hidden"] });
        });
        await p.context.addCookies([{ name: "outside-walk", value: "held", domain: `.${NAME}`, path: "/", secure: true, sameSite: "None" }]);
        p.context.on("console", (m) => m.text().startsWith("outside-walk later: ") && p.later.push(m.text().slice("outside-walk later: ".length)));
        return p;
    };
    one = await someone("one");

    const appFrame = (p) => frameOf(p.page, APP);
    /** The app's page under Home's bar, ready: its buttons take a press. */
    const appReady = async (p) => {
        const frame = await until(`${APP}'s page under Home's bar`, async () => ((await homeState(p.page)).active === APP ? appFrame(p) : undefined));
        await frame.locator("#ask:not([disabled])").waitFor({ state: "visible", timeout: T });
        return frame;
    };
    /** A field of the app's page holds `text`: pressed where it is drawn, what it held replaced by the keys. */
    const fill = async (p, field, text, what) => {
        const frame = appFrame(p);
        if ((await frame.locator(field).inputValue()) === text) return;
        await intoSight(p.page, frame, field);
        await press(p, p.page, frame, field, what);
        await p.page.keyboard.press("ControlOrMeta+A");
        await p.page.keyboard.type(text);
        const has = await frame.locator(field).inputValue();
        check(has === text, `${what}: the field holds "${has}", not "${text}"`);
    };
    /** A button of the app's page, pressed where it is drawn; how many answers the page had before. */
    const pressApp = async (p, button, what) => {
        const frame = appFrame(p);
        const { n } = await outNow(frame);
        await intoSight(p.page, frame, button);
        await press(p, p.page, frame, button, what);
        return n;
    };
    /** NO ANSWER CAME: whether the app's page took the press at all (it says what it was pressed for until it has an answer), so that the failure says on which side of the page it stopped. */
    const unanswered = (p) => async (e) => {
        const busy = await outNow(appFrame(p)).then((now) => now.busy, () => undefined);
        throw new Error(`${e.message}; the app's page ${busy === undefined ? "could not be read" : busy ? `TOOK THE PRESS (it waits for "${busy}")` : "TOOK NO PRESS (it waits for nothing)"}`);
    };
    /** The page's next answer after its `n`th. */
    const answered = (p, n, what = "the answer on the app's page", ms = SOON) =>
        until(
            what,
            async () => {
                const now = await outNow(appFrame(p));
                return now.n > n ? now : undefined;
            },
            ms,
        ).catch(unanswered(p));
    /** After a press on "Ask Home": Home's question is in the bar, or the page has its answer (whichever comes). */
    const askedOrAnswered = (p, n) =>
        until(
            "a question of Home's, or the answer on the app's page",
            async () => {
                if (await barNow(p.page)) return { bar: true };
                const now = await outNow(appFrame(p));
                return now.n > n ? { bar: false, ...now } : undefined;
            },
            SOON,
        ).catch(unanswered(p));
    /** "Ask Home" for `host`, on a press. */
    const ask = async (p, host) => {
        await fill(p, "#host", host, "the app's page: the server's field");
        return askedOrAnswered(p, await pressApp(p, "#ask", `the app's page: "Ask Home" (${host})`));
    };
    /** "Contact it" for `host`: the app's plugin makes the request; what the page then shows. */
    const contact = async (p, host, ms = SOON) => {
        await fill(p, "#host", host, "the app's page: the server's field");
        return answered(p, await pressApp(p, "#request", `the app's page: "Contact it" (${host})`), "what became of the plugin's request, on the app's page", ms);
    };
    /** The plugin's request was refused because the host has no line: the kind, and the supervisor's words with the host in them. */
    const noLine = (now, host) => now.what === "request" && now.state === "refused" && now.kind === "not-allowed" && now.words.includes(NO_LINE) && now.words.includes(host);
    const requestSaid = (now) => (now.state === "answered" ? `answered ${now.status}: "${now.words}"` : `${now.state}: "${now.words}"`);
    /** What the dock last told the app's page about hosts, as it came. */
    const lastSaid = (now) => now.said[now.said.length - 1] ?? {};
    /** Home's question about `host` is in the bar, whole in the window: its words, as read. */
    const questionFor = async (p, host) => {
        const { page } = p;
        const now = await barNow(page);
        check(now, `Home's question about ${host} is not in the bar`);
        const network = /^.* It is a server outside (.+)\. Nobody here vouches for it\.$/.exec(now.sentence)?.[1] ?? "";
        check(
            same(now.bold, [NAMED, host]) && !!network && now.sentence === `Let ${NAMED} contact ${host}? It is a server outside ${network}. ${NOBODY}` && now.means === `${MEANS} ${KEPT}` && same(now.answers, ANSWERS),
            `Home's question should name the app (${NAMED}) and the host WITH ITS PORT (${host}), say that nobody vouches for it and what allowing means, and offer "Allow" and "Don't allow": it says ${JSON.stringify(now)}`,
        );
        for (const [part, what] of [["#host-ask > b >> nth=1", "the host in Home's question"], ["#host-means", "what allowing means, in Home's question"], ['#bar [data-do="host-yes"]', '"Allow"'], ['#bar [data-do="host-no"]', '"Don\'t allow"']]) await inView(page, page.locator(part), what); // prettier-ignore
        return { ...now, network };
    };
    /** When the person last answered a question of Home's about hosts (the walk's clock): the dock's hold begins there. */
    let answeredAt = 0;
    /** One of the question's two answers, pressed once it takes a press. */
    const answerBar = async (p, does, what) => {
        const { page } = p;
        await until(`Home's question: ${what} takes a press`, () => page.evaluate((does) => document.querySelector(`#bar [data-do="${does}"]`)?.disabled === false, does), SOON);
        await press(p, page, page, `#bar [data-do="${does}"]`, `Home's question: ${what}`);
        answeredAt = Date.now();
        await until("Home's question gone from the bar", async () => !(await barNow(page)), SOON);
    };
    /** The dock's hold after the person's last answer is over: a press counts as one again. (The clock's: the rule is one of time; the walk is quicker than a person.) */
    const holdOver = () => until("the dock's hold after an answer over", async () => Date.now() - answeredAt > HOLD_MS + 300, HOLD_MS + 5000);

    /** Home's own page with its grid of icons in front. */
    const toGrid = async (p) => {
        const { page } = p;
        if (!(await page.locator("#desktop:not([hidden])").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-net.open").count())) await press(p, page, page, "#net", "Home's bar: the network's button");
            await page.waitForSelector("#panel-net.open", { timeout: T });
            await press(p, page, page, '#panel-net.open [data-do="desktop"]:visible', "the network's menu: Home's own page");
        }
        await page.waitForFunction(() => window.__home?.store?.read === true && !document.getElementById("desktop").hidden && !document.getElementById("launcher-root").hidden && !!document.querySelector("#track .slot"), null, { timeout: T });
    };
    /** THE PERSON ADDS THE APP AND OPENS IT FROM HOME'S GRID: the App Store's icon, "Add" beside the app in the store's list, the way back, the app's icon. */
    const addAndOpen = async (p) => {
        const { page } = p;
        await toGrid(p);
        await press(p, page, page, icon(STORE), "Home's grid: the App Store's icon");
        await page.waitForFunction(() => !document.getElementById("store-screen").hidden, null, { timeout: T });
        const add = `[data-store-app="${APP}"] .app-add`;
        await until(`the store's list offers "Add" beside ${APP}`, () => page.locator(add).count(), SOON);
        await intoSight(page, page, add);
        const before = counted(p);
        await press(p, page, page, add, `the store's list: "Add" beside ${NAMED}`);
        await page.waitForFunction((app) => document.querySelector(`[data-store-app="${app}"] .app-open`)?.textContent === "Open", APP, { timeout: T });
        const cost = await costs(p, before, { pushes: 1, prompts: 0 }, '"Add"');
        await intoSight(page, page, "#store-back");
        await press(p, page, page, "#store-back", 'the store\'s list: the way back ("Home")');
        await page.waitForFunction((selector) => document.getElementById("store-screen").hidden && !document.getElementById("launcher-root").hidden && !!document.querySelector(selector), icon(APP), { timeout: T });
        const screen = (await screensOf(page)).findIndex((keys) => keys.includes(APP));
        const pager = () => page.evaluate(() => ({ at: document.getElementById("pager").scrollLeft, wide: document.getElementById("pager").clientWidth }));
        const now = await pager();
        if (screen > 0 && Math.abs(now.at - screen * now.wide) >= 0.6) {
            await press(p, page, page, `#dots .dot:nth-child(${screen + 1})`, "Home's grid: the dot of the screen the app's icon stands on");
            await until("the grid's screen with the app's icon in front", async () => Math.abs((await pager()).at - screen * now.wide) < 0.6, SOON);
        }
        await press(p, page, page, icon(APP), `Home's grid: the icon of ${NAMED}`);
        await appReady(p);
        return cost;
    };
    /** Settings, section Apps, from the account's menu. */
    const toSettings = async (p) => {
        const { page } = p;
        const pane = page.locator('#settings .st-pane[data-section="apps"]');
        if (!(await page.locator("#settings:not([hidden])").isVisible().catch(() => false))) {
            await accountMenu(p);
            await press(p, page, page, '#panel-me.open [data-do="me-settings"]:visible', 'the account menu: "Settings"');
            await page.waitForSelector("#settings:not([hidden])", { timeout: T });
        }
        if (!(await pane.isVisible().catch(() => false))) await press(p, page, page, '#settings [data-settings-go="apps"]:visible', 'Settings: the section "Apps"');
        await pane.waitFor({ state: "visible", timeout: T });
        await until("the account menu gone from sight", () => page.evaluate(() => getComputedStyle(document.getElementById("panel-me")).visibility === "hidden"), SOON);
    };
    /** Out of Settings by the browser's Back, to the app's page: once in a wide window; in a narrow one a section is a page of its own, and Back from it is Settings' list. How many it took. */
    const backToApp = async (p) => {
        let backs = 0;
        for (let there = false; !there && backs < 3; backs += 1) {
            await p.page.goBack({ waitUntil: "commit" });
            there = await until("the app's page in front, Settings gone", async () => (await homeState(p.page)).active === APP && (await p.page.locator("#settings").isHidden()), 3000).catch(() => false);
        }
        await appReady(p);
        return backs;
    };
    /** Settings says what it should: the lines (each in the note's words) and the hosts asked and not allowed (each in its row's words), each as a set. */
    const settingsHolds = (now, lines, refused) =>
        !!now &&
        sameSet(now.lines.map((line) => line.host), lines) &&
        now.lines.every((line) => line.app === APP && line.shown === line.host && line.under === `${LISTED} may contact it` && line.press === "Remove" && line.called === `Stop ${LISTED} contacting ${line.host}`) &&
        now.heads.includes("May contact these hosts") === lines.length > 0 &&
        sameSet(now.refused.map((row) => row.host), refused) &&
        now.refused.every((row) => row.app === APP && row.shown === row.host && row.under === `You said no. ${LISTED} is not heard on it until you remove this` && row.press === "Remove" && row.called === `Let ${LISTED} ask about ${row.host} again`) &&
        now.heads.includes("Asked and not allowed") === refused.length > 0;
    const settingsSaid = (now) => (now ? `heads ${JSON.stringify(now.heads)}; may contact: ${JSON.stringify(now.lines.map((line) => [line.shown, line.under, line.press]))}; asked and not allowed: ${JSON.stringify(now.refused.map((row) => [row.shown, row.under, row.press]))}` : "Settings is not shown");

    /**
     * THE SUPERVISOR'S OWN LIST ON THIS DEVICE, read in the supervisor's frame under Home's page by the door that frame
     * leaves a developer and a test (Supervisor ui/src/host-entry.ts `outsideHosts`): the lines kept for the account
     * NAMED `user` and this app, each as [plugin, host, "allowed" | "refused"]. (It is no page's to call: only code run
     * in that frame's own context reaches it.)
     */
    const listAt = async (p, user) => {
        const frame = p.page.frames().find((f) => f.parentFrame() === p.page.mainFrame() && f.url().startsWith(`${SUPERVISOR}/host.html`));
        check(frame, "Home's page has no frame of the supervisor's to read its list in");
        const lines = await frame.evaluate((user) => globalThis.outsideHosts.list(user), user);
        return lines.filter((line) => line.app === APP).map((line) => [line.via, line.host, line.refused === true ? "refused" : line.refused === undefined ? "allowed" : `refused: ${JSON.stringify(line.refused)}`]);
    };
    /** The same as a set of [host, kind], where every line is of the app's own plugin. */
    const listHolds = (lines, allowed, refused) => lines.every((line) => line[0] === APP) && sameSet(lines.map((line) => `${line[1]} ${line[2]}`), [...allowed.map((host) => `${host} allowed`), ...refused.map((host) => `${host} refused`)]);
    /** A name of an account that is not the person's: what the supervisor keeps under it is another person's list. */
    const SOMEBODY_ELSE = "ow7nobody1";
    /** NO TRANSACTION SINCE `before`: every one the browser pushed since, as it was answered. */
    const pushedSince = async (p, before) => {
        const pushed = since(p, before).pushes;
        await Promise.all(pushed.map((x) => x.read));
        return pushed;
    };

    await step(one, `1. ${USER} signs up by passkey from the front page and is in Home`, async () => {
        const said = await signUp(one, USER);
        promptsOfSignUp = counted(one).prompts;
        pushesOfSignUp = counted(one).pushes;
        return said;
    });

    if (runs(2))
        await step(one, `2. ${USER} adds the app in the App Store's list and opens it by its icon; NEVER ASKED, its plugin's request to ${S} is refused and the server hears nothing`, async () => {
            const cost = await addAndOpen(one);
            const frame = appFrame(one);
            const mark = server.record.length;
            const now = await contact(one, S, T);
            check(noLine(now, S) && heard(mark).length === 0, `never asked: the plugin's request to ${S} should be refused as not allowed, in the supervisor's words, and the server hear nothing; the page says ${JSON.stringify([now.state, now.kind, now.words])}, the server heard ${heardSaid(heard(mark))}`);
            return `"Add": ${cost}; the app's page is ${new URL(frame.url()).host} under Home's bar; its plugin's request: ${now.kind}, "${now.words}"; the server heard nothing`;
        });

    if (runs(3))
        await step(
            one,
            `3. NO PRESS BEHIND IT: the page asks about ${S} by itself once the browser says no press is in force: no question, answered no`,
            async () => {
                const { page } = one;
                await fill(one, "#host", S, "the app's page: the server's field");
                const [met, told] = [one.met.length, one.later.length];
                const n = await pressApp(one, "#ask-later", 'the app\'s page: "Ask Home later"');
                // (NO PAGE IS ASKED ANYTHING until the app's page has said, on the console, what became of its ask: a question of the walk's to a page counts as a press there.)
                const said = await until("the app's page saying what became of its ask", async () => one.later[told], SOON).catch(() => undefined);
                if (!said) {
                    const up = await barNow(page);
                    check(false, up ? `asked with no press, HOME PUT ITS QUESTION all the same: "${up.sentence}"` : `the app's page said nothing of its ask in ${SOON / 1000} s, and no question is up`);
                }
                const now = await answered(one, n);
                const why = lastSaid(now);
                check(said === "no" && now.what === "later" && now.state === "no" && why.why === "no-press" && one.met.length === met && !(await barNow(page)), `asked with no press, the app should be answered no (the dock: "no-press") and no question be drawn: the page says ${JSON.stringify([now.state, now.text, now.words])}, the dock told it ${JSON.stringify(why)}, questions drawn meanwhile: ${JSON.stringify(one.met.slice(met))}`);
                return `answered no (the dock told the page: ${JSON.stringify(why)}); no question was drawn`;
            },
            { fatal: false },
        );

    if (runs(4))
        await step(one, "4. NOT A NAME: an address in numbers, the same with a port, one label, an address with its scheme, a host with a path: no question for any", async () => {
            const tries = [["127.0.0.1", "no"], [`127.0.0.1:${PORTS[0]}`, "refused"], ["localhost", "refused"], [`https://${S}`, "refused"], [`${S}/a`, "refused"]]; // prettier-ignore
            const [met, mark] = [one.met.length, server.record.length];
            const seen = [];
            for (const [host] of tries) {
                const now = await ask(one, host);
                check(!now.bar, `Home put its question for "${host}": ${JSON.stringify(await barNow(one.page))}`);
                seen.push([host, now.state, now.state === "refused" ? now.words : (lastSaid(now).why ?? "")]);
            }
            check(
                same(seen.map((one) => one[1]), tries.map((one) => one[1])) && seen.slice(1).every((one) => one[2] === "refused: not the domain of a host") && one.met.length === met && heard(mark).length === 0,
                `none should be asked about, the first answered no and the others refused as "not the domain of a host", and the server hear nothing: seen ${JSON.stringify(seen)}; questions drawn: ${JSON.stringify(one.met.slice(met))}; the server heard ${heardSaid(heard(mark))}`,
            );
            return `no question for any; ${seen.map((one) => `"${one[0]}": ${one[1]}${one[2] ? ` (${one[2]})` : ""}`).join("; ")}`;
        });

    if (runs(5))
        await step(one, `5. ONE HOST: "Ask Home" for ${S}: Home's question names the app and the host with its port; "Allow": the app is answered yes; its plugin's request reaches the server, with no cookie and no Authorization, and the answer comes back to the page`, async () => {
            const { page } = one;
            expected.push(`bar ${S}`);
            const asked = await ask(one, S);
            check(asked.bar, `a press on "Ask Home" for ${S} should bring Home's question: the page says ${JSON.stringify([asked.state, asked.text, asked.words])}, the dock told it ${JSON.stringify(asked.said ? lastSaid(asked) : null)}`);
            const question = await questionFor(one, S);
            const n = (await outNow(appFrame(one))).n;
            const before = counted(one);
            await answerBar(one, "host-yes", '"Allow"');
            const yes = await answered(one, n);
            check(yes.what === "ask" && yes.state === "yes", `after "Allow" the app should be answered yes: the page says ${JSON.stringify([yes.state, yes.text, yes.words])}, the dock told it ${JSON.stringify(lastSaid(yes))}`);
            const cost = await costs(one, before, { pushes: 0, prompts: 0 }, '"Allow"');
            const cookie = (await one.context.cookies(`https://${S}/`)).some((c) => c.name === "outside-walk");
            check(cookie, `the walk's own footing: the browser holds no cookie for ${S}, so "no cookie was sent" would say nothing`);
            const mark = server.record.length;
            const began = Date.now();
            const now = await contact(one, S, T);
            const took = Date.now() - began;
            const got = heard(mark);
            const gets = got.filter((r) => r.method === "GET");
            const r = gets[0];
            check(now.state === "answered" && now.status === "200" && gets.length === 1 && now.words === `heard GET ${now.path} at ${PORTS[0]} #${r?.n}`, `the plugin's request to ${S} should be answered by the server, and the page show that answer: the page says ${JSON.stringify([now.state, now.status || now.kind, now.words])}, ${took} ms after the press; the server heard ${heardSaid(got)}${got.length ? ` (the first ${got[0].at - began} ms after the press)` : ""}`);
            check(r.port === PORTS[0] && r.host === S && r.url === now.path && got.every((x) => x.port === PORTS[0]), `the server should have heard that one request, at ${S}: it heard ${heardSaid(got)}`);
            check(got.every((x) => x.headers.cookie === undefined), `NO COOKIE should be sent to the server (the browser holds one for it): it heard ${JSON.stringify(got.map((x) => x.headers.cookie))}`);
            check(got.every((x) => x.headers.authorization === undefined), `no Authorization should be sent to the server: it heard ${JSON.stringify(got.map((x) => x.headers.authorization))}`);
            check(r.headers.origin === SUPERVISOR, `the request's Origin should be the supervisor's (${SUPERVISOR}): the server read ${JSON.stringify(r.headers.origin)}`);
            return `Home asked "${question.sentence}" with "${question.means}", whole in the window; "Allow": yes, ${cost}; the server heard ${heardSaid(got)}: Origin ${r.headers.origin}, no cookie (the browser holds one), no Authorization, Referer ${JSON.stringify(r.headers.referer ?? null)}${got.length > 1 ? `, and ${got.length - 1} request(s) before it (${got.filter((x) => x !== r).map((x) => x.method).join(", ")})` : ""}; the page shows ${requestSaid(now)}`;
        });

    if (runs(6))
        await step(one, `6. THE LINE IS FOR THAT HOST AND PORT ONLY: the plugin's requests to ${S0} (no port) and to ${S2} (the other port) are refused, and the server hears nothing`, async () => {
            const mark = server.record.length;
            const [bare, other] = [await contact(one, S0), await contact(one, S2)];
            check(noLine(bare, S0) && noLine(other, S2) && heard(mark).length === 0, `with a line for ${S} only, the plugin's requests to ${S0} and to ${S2} should be refused as not allowed and the server hear nothing: the page says ${JSON.stringify([bare.state, bare.kind ?? bare.status, bare.words])} and ${JSON.stringify([other.state, other.kind ?? other.status, other.words])}; the server heard ${heardSaid(heard(mark))}`);
            return `${S0}: ${bare.kind}, "${bare.words}"; ${S2}: ${other.kind}, "${other.words}"; the server heard nothing`;
        });

    if (runs(7))
        await step(one, `7. WHAT THE ALLOWANCE DOES NOT OPEN: the page's own request to ${S} fails by the page's policy; the page's own "add" for ${S2} is taken by nobody`, async () => {
            const mark = server.record.length;
            await fill(one, "#host", S, "the app's page: the server's field");
            const failed = await answered(one, await pressApp(one, "#own", 'the app\'s page: "Fetch it myself"'));
            // (The browser says which rule of the page's policy stopped a request in an event of its own, which may come after the request has failed.)
            const own = await until("the browser's word on the page's policy", async () => {
                const now = await outNow(appFrame(one));
                return now.blocks >= 1 ? now : undefined;
            }, 5000).catch(() => failed); // prettier-ignore
            check(own.what === "own" && own.state === "failed" && own.blocks >= 1 && own.blocked.startsWith(`connect-src https://${S}`) && heard(mark).length === 0, `the page's own request to the allowed ${S} should fail, stopped by the page's policy (connect-src), and the server hear nothing: the page says ${JSON.stringify([own.state, own.status, own.text, own.words])}, the browser said of its policy ${JSON.stringify(own.blocked)}; the server heard ${heardSaid(heard(mark))}`);
            await fill(one, "#host", S2, "the app's page: the server's field");
            const refusals = () => one.all.filter((line) => line.includes(NOT_ITS_PAGE)).length;
            const refusedBefore = refusals();
            const sent = await answered(one, await pressApp(one, "#add", 'the app\'s page: "Add it myself"'));
            check(sent.what === "add" && Number(sent.sent) >= 2, `the page should have sent its own "add" to Home's page and to the frames beside it: it says ${JSON.stringify([sent.state, sent.text])}`);
            // (The supervisor's frame says on the console that it took no message from a window that is not its page. Waited for, not required: what is required is below.)
            const told = await until("the supervisor's frame saying it took no such message", async () => refusals() > refusedBefore, 5000).catch(() => false);
            if (!told) note(one.tag, `after the page's own "add", no frame said "${NOT_ITS_PAGE}" on the console in 5 s`);
            const after = await contact(one, S2);
            check(noLine(after, S2) && after.replies === "" && heard(mark).length === 0, `the page's own "add" for ${S2} should be answered by nobody and write no line: the plugin's request then says ${JSON.stringify([after.state, after.kind ?? after.status, after.words])}, answers to the "add": ${after.replies || "none"}; the server heard ${heardSaid(heard(mark))}`);
            return `its own request: "${own.words}", the browser's word: "${own.blocked}", the server heard nothing; its own "add" went to ${sent.sent} windows, answered by none${told ? `, and the supervisor's frame said "${NOT_ITS_PAGE}"` : ""}; the plugin's request to ${S2} after it: ${after.kind}`;
        });

    if (runs(8))
        await step(one, `8. SETTINGS, section Apps: ${S} is listed in the note's words, alone; "Remove" takes it away; the plugin's request is refused again`, async () => {
            const { page } = one;
            await toSettings(one);
            const row = `#settings button[data-do="host-remove"][data-app="${APP}"][data-host="${S}"]`;
            const listed = await until(`Settings, section Apps: a line for ${S}`, async () => ((await page.locator(row).count()) ? settingsNow(page) : undefined), SOON).catch(async () => settingsNow(page));
            check(settingsHolds(listed, [S], []), `Settings should list ${S}, alone, as "${LISTED} may contact it" with "Remove", under "May contact these hosts", and nothing asked and not allowed: it has ${settingsSaid(listed)}`);
            await intoSight(page, page, row);
            await press(one, page, page, row, `Settings: "Remove" on the line of ${S}`);
            const gone = await until("the line gone from Settings", async () => {
                const now = await settingsNow(page);
                return now && !now.lines.length ? now : undefined;
            }, SOON).catch(async () => settingsNow(page)); // prettier-ignore
            check(settingsHolds(gone, [], []), `after "Remove" Settings should list no host: it has ${settingsSaid(gone)}`);
            const backs = await backToApp(one);
            const mark = server.record.length;
            const now = await contact(one, S, T);
            check(noLine(now, S) && heard(mark).length === 0, `after "Remove" the plugin's request to ${S} should be refused as not allowed and the server hear nothing: the page says ${JSON.stringify([now.state, now.kind ?? now.status, now.words])}; the server heard ${heardSaid(heard(mark))}`);
            return `listed: ${settingsSaid(listed)}; after "Remove": ${settingsSaid(gone)}; back in the app by the browser's Back (${backs}); the plugin's request: ${now.kind}; the server heard nothing`;
        });

    if (runs(9))
        await step(one, `9. "DON'T ALLOW" for ${S2}: the app is answered no; the supervisor's list has the line, REFUSED, for this account only; it allows nothing, and it is kept: asked again on a press, no question; NO TRANSACTION`, async () => {
            await holdOver();
            expected.push(`bar ${S2}`);
            const asked = await ask(one, S2);
            check(asked.bar, `a press on "Ask Home" for ${S2} should bring Home's question: the page says ${JSON.stringify([asked.state, asked.text, asked.words])}, the dock told it ${JSON.stringify(asked.said ? lastSaid(asked) : null)}`);
            const question = await questionFor(one, S2);
            const n = (await outNow(appFrame(one))).n;
            const before = counted(one);
            await answerBar(one, "host-no", '"Don\'t allow"');
            const refusedAt = answeredAt;
            const no = await answered(one, n);
            check(no.what === "ask" && no.state === "no", `after "Don't allow" the app should be answered no: the page says ${JSON.stringify([no.state, no.text, no.words])}`);
            const cost = await costs(one, before, { pushes: 0, prompts: 0 }, '"Don\'t allow"');
            // WHERE THE REFUSAL IS: a line of the supervisor's own list, refused, under this account's name and no other's.
            const [mine, theirs] = [await listAt(one, USER), await listAt(one, SOMEBODY_ELSE)];
            check(listHolds(mine, [], [S2]), `after "Don't allow" the supervisor's list should have ONE line for ${USER} and the app, ${S2}, REFUSED: it has ${JSON.stringify(mine)}`);
            check(theirs.length === 0, `ONE PERSON'S REFUSAL IS NOT ANOTHER'S: the supervisor's list for another account's name (${SOMEBODY_ELSE}) should have nothing: it has ${JSON.stringify(theirs)}`);
            const after = await contact(one, S2);
            const second = server.record.filter((r) => r.port === PORTS[1]);
            check(noLine(after, S2) && second.length === 0, `A REFUSED LINE ALLOWS NOTHING: after "Don't allow" the plugin's request to ${S2} should be refused in the words of a host with no line, and the server hear nothing at its second port: the page says ${JSON.stringify([after.state, after.kind ?? after.status, after.words])}; the server heard there ${heardSaid(second)}`);
            await holdOver();
            const met = one.met.length;
            const again = await ask(one, S2);
            const why = again.bar ? {} : lastSaid(again);
            check(!again.bar && again.state === "no" && why.why === "refused-before" && one.met.length === met, again.bar ? `asked again after "Don't allow" (and after the dock's hold), HOME PUT ITS QUESTION AGAIN: the refusal was not kept` : `asked again after "Don't allow", the page says ${JSON.stringify([again.state, again.words])} and the dock told it ${JSON.stringify(why)}`);
            // "DON'T ALLOW" COSTS THE PERSON NO TRANSACTION, not at the answer and not later (seconds have gone by: the dock's hold).
            const pushed = await pushedSince(one, before);
            const waited = ((Date.now() - refusedAt) / 1000).toFixed(1);
            check(pushed.length === 0, `"Don't allow" should cost NO TRANSACTION: ${waited} s after the answer the browser has pushed ${pushed.length} since the question was answered (${pushed.map((x) => `answered ${outcomeOf(x)}`).join(" | ")})`);
            return `Home asked "${question.sentence}"; "Don't allow": no, ${cost}; the supervisor's list for ${USER}: ${JSON.stringify(mine)}, for ${SOMEBODY_ELSE}: nothing; the plugin's request: ${after.kind}, "${after.words}"; the second port has heard nothing at all; asked again on a press ${waited} s after the answer: no question, answered no (the dock: ${JSON.stringify(why)}); transactions the browser pushed since "Don't allow", by then: 0`;
        });

    if (runs(10))
        await step(one, `10. A LIST (${S}, ${W}, ${S0}): ONE sheet, a row and a tick for each; ${S0} unticked, "Allow": yes, yes, no; in the moment after the answer a press puts no question; after it, it does`, async () => {
            const { page } = one;
            const hosts = [S, W, S0];
            await holdOver();
            await fill(one, "#host", P, "the app's page: the server's field");
            await fill(one, "#hosts", hosts.join(","), "the app's page: the field of several servers");
            expected.push(`sheet ${hosts.join(",")}`);
            const n = await pressApp(one, "#ask-list", 'the app\'s page: "Ask Home for all"');
            const up = await until("Home's sheet about the list, or the answer on the app's page", async () => (await sheetNow(page)) ?? ((await outNow(appFrame(one))).n > n ? { none: await outNow(appFrame(one)) } : undefined), SOON);
            check(!up.none, `a press on "Ask Home for all" should bring Home's sheet: the page says ${JSON.stringify(up.none && [up.none.state, up.none.text, up.none.words])}`);
            const network = /^They are outside (.+)\.$/.exec(up.outside ?? "")?.[1] ?? "";
            check(
                up.sheets === 1 && !(await barNow(page)) && up.title === `Let ${NAMED} contact these servers?` && !!network && up.means === `${MEANS_EACH} ${KEPT}` && same(up.rows, hosts.map((host) => ({ host, known: NOBODY, ticked: true }))) && same(up.answers.map((a) => a[0]), ["Allow", "Don't allow"]),
                `ONE sheet should be up, naming the app, with a row and a tick for each of ${hosts.join(", ")} (each as it will be requested), that they are outside the network and what allowing means: it has ${JSON.stringify(up)}`,
            );
            const box = `#hosts-ask-rows li:nth-child(3) input[type="checkbox"]`;
            for (const [part, what] of [["#hosts-ask-title", "the sheet's question"], ["#hosts-ask-rows li:nth-child(1) .hosts-host", `the sheet's row of ${S}`], [box, `the tick of ${S0}`], ["#hosts-ask-means", "what allowing means, on the sheet"], ["#hosts-ask-allow", 'the sheet\'s "Allow"']]) await inView(page, page.locator(part), what); // prettier-ignore
            await press(one, page, page, box, `Home's sheet: the tick of ${S0}`);
            const ticked = await until("the tick taken off, and the sheet's answers drawn whole", async () => {
                const now = await sheetNow(page);
                return now && now.rows[2].ticked === false && now.answers.every((a) => a[1] === false && a[2] === "1") ? now : undefined;
            }, SOON); // prettier-ignore
            check(same(ticked.rows.map((row) => row.ticked), [true, true, false]), `the sheet's ticks should be on, on, off: ${JSON.stringify(ticked.rows)}`);
            const before = counted(one);
            const [met, mark] = [one.met.length, server.record.length];
            await press(one, page, page, "#hosts-ask-allow", 'Home\'s sheet: "Allow"');
            const at = (answeredAt = Date.now());
            const said = await answered(one, n);
            check(said.what === "list" && said.state === "yes,yes,no" && !(await sheetNow(page)), `after "Allow" with ${S0} unticked the app should be answered yes, yes, no and the sheet be gone: the page says ${JSON.stringify([said.state, said.words])}`);
            // IN THE MOMENT AFTER THE ANSWER: a press on "Ask Home" for a host that has no line (the field holds it already).
            const inHold = await askedOrAnswered(one, await pressApp(one, "#ask", `the app's page: "Ask Home" (${P}), in the moment after the answer`));
            const took = Date.now() - at;
            check(took < INSIDE_MS, `the walk itself was too slow to show the hold: its press came ${took} ms after the answer`);
            check(!inHold.bar && inHold.state === "no" && lastSaid(inHold).why === "no-press" && one.met.length === met, inHold.bar ? `${took} ms after the answer, a press on "Ask Home" for ${P} PUT HOME'S QUESTION: the hold after an answer was not kept` : `${took} ms after the answer, the ask for ${P} was answered ${JSON.stringify([inHold.state, inHold.words])}, the dock told the page ${JSON.stringify(lastSaid(inHold))}`);
            const kept = await ask(one, S);
            check(!kept.bar && kept.state === "yes", `the ask for ${S}, which has its line, should be answered yes with no question: ${kept.bar ? "Home put its question" : JSON.stringify([kept.state, kept.words])}`);
            const cost = await costs(one, before, { pushes: 0, prompts: 0 }, 'the sheet\'s "Allow"');
            const [first, under, bare] = [await contact(one, S), await contact(one, W), await contact(one, S0)];
            const got = heard(mark).filter((r) => r.method === "GET");
            check(
                first.state === "answered" && under.state === "answered" && noLine(bare, S0) && same(got.map((r) => [r.host, r.url, r.port]), [[S, first.path, PORTS[0]], [W, under.path, PORTS[0]]]) && heard(mark).every((r) => r.headers.cookie === undefined),
                `the plugin should reach ${S} and ${W} (a line each) and be refused for ${S0}: the page says ${requestSaid(first)}; ${requestSaid(under)}; ${JSON.stringify([bare.state, bare.kind ?? bare.status, bare.words])}; the server heard ${heardSaid(heard(mark))}`,
            ); // prettier-ignore
            // EACH ROW IS KEPT IN THE ONE LIST: the ticked two allowed, the unticked one refused, beside what step 9 refused.
            const lines = await listAt(one, USER);
            check(listHolds(lines, [S, W], [S0, S2]), `after the sheet's "Allow" the supervisor's list should have ${S} and ${W} allowed, and ${S0} (not ticked) and ${S2} (step 9) refused: it has ${JSON.stringify(lines)}`);
            await holdOver();
            expected.push(`bar ${P}`);
            const later = await ask(one, P);
            check(later.bar, `after the hold, a press on "Ask Home" for ${P} should bring Home's question: the page says ${JSON.stringify([later.state, later.words])}, the dock told it ${JSON.stringify(later.said ? lastSaid(later) : null)}`);
            await questionFor(one, P);
            const m = (await outNow(appFrame(one))).n;
            await answerBar(one, "host-no", '"Don\'t allow"');
            const no = await answered(one, m);
            check(no.state === "no", `"Don't allow" for ${P}: the page says ${JSON.stringify([no.state, no.words])}`);
            // (The row that was not ticked was refused seconds ago, before the hold: no transaction came of it.)
            const pushed = await pushedSince(one, before);
            check(pushed.length === 0, `the sheet's answer, its unticked row with it, should cost NO TRANSACTION: ${((Date.now() - at) / 1000).toFixed(1)} s after it the browser has pushed ${pushed.length} (${pushed.map((x) => `answered ${outcomeOf(x)}`).join(" | ")})`);
            return `one sheet: "${up.title}" "${up.outside}" rows ${JSON.stringify(up.rows.map((row) => [row.host, row.known]))}; answered ${said.state} ("${said.words}"), ${cost}; the supervisor's list: ${JSON.stringify(lines.map((line) => line.slice(1)))}; ${took} ms after the answer a press for ${P}: no question, no (the dock: ${JSON.stringify(lastSaid(inHold))}), and for ${S}: yes; the server heard ${heardSaid(got)}; ${S0}: ${bare.kind}; after the hold the same press for ${P} put the question ("Don't allow"); transactions the browser pushed since the sheet's "Allow", by then: 0`;
        });

    let kept = [[S, W], [S2, S0, P]]; // prettier-ignore
    if (runs(11))
        await step(
            one,
            `11. Settings again, as the tab is (drawn before any of these was written): the lines of ${S} and ${W}, and the three hosts asked and not allowed`,
            async () => {
                await toSettings(one);
                const now = await until("Settings with its two lines and three refusals", async () => {
                    const now = await settingsNow(one.page);
                    return settingsHolds(now, ...kept) ? now : undefined;
                }, SOON).catch(async () => settingsNow(one.page)); // prettier-ignore
                check(settingsHolds(now, ...kept), `Settings should list ${kept[0].join(" and ")} as "${LISTED} may contact it", and ${kept[1].join(", ")} as asked and not allowed: after ${SOON / 1000} s it has ${settingsSaid(now)}`);
                return settingsSaid(now);
            },
            { fatal: false },
        );

    if (runs(12))
        await step(
            one,
            `12. A REFUSAL IS TAKEN BACK AS A LINE IS: "Remove" on ${P} under "Asked and not allowed": gone at once; asked on a press, the question comes again; "Allow" in the bar: Settings lists ${P} at once; NO TRANSACTION`,
            async () => {
                const { page } = one;
                const before = counted(one);
                await toSettings(one);
                const row = `#settings button[data-do="host-forget"][data-app="${APP}"][data-host="${P}"]`;
                await until(`Settings, section Apps: ${P} under "Asked and not allowed"`, () => page.locator(row).count(), SOON).catch(() => undefined);
                await intoSight(page, page, row);
                await press(one, page, page, row, `Settings: "Remove" on ${P}, asked and not allowed`);
                const left = [[S, W], [S2, S0]]; // prettier-ignore
                const gone = await until("the refusal gone from Settings", async () => {
                    const now = await settingsNow(page);
                    return settingsHolds(now, ...left) ? now : undefined;
                }, SOON).catch(async () => settingsNow(page)); // prettier-ignore
                check(settingsHolds(gone, ...left), `after "Remove" on ${P} Settings should list ${left[0].join(" and ")}, and only ${left[1].join(" and ")} as asked and not allowed: it has ${settingsSaid(gone)}`);
                const without = await listAt(one, USER);
                check(listHolds(without, left[0], left[1]), `after "Remove" on ${P} the supervisor's list should have no line for it: it has ${JSON.stringify(without)}`);
                const backs = await backToApp(one);
                // TAKEN BACK, IT IS ASKED ABOUT AS A HOST NEVER ASKED ABOUT: on a press, after the dock's hold.
                await holdOver();
                expected.push(`bar ${P}`);
                const asked = await ask(one, P);
                check(asked.bar, asked.bar ? "" : `the refusal of ${P} was taken back in Settings: a press on "Ask Home" should bring Home's question again: the page says ${JSON.stringify([asked.state, asked.words])}, the dock told it ${JSON.stringify(lastSaid(asked))}`);
                await questionFor(one, P);
                const n = (await outNow(appFrame(one))).n;
                await answerBar(one, "host-yes", '"Allow"');
                const yes = await answered(one, n);
                check(yes.what === "ask" && yes.state === "yes", `after "Allow" for ${P} the app should be answered yes: the page says ${JSON.stringify([yes.state, yes.text, yes.words])}, the dock told it ${JSON.stringify(lastSaid(yes))}`);
                // THE BAR'S "ALLOW", AFTER SETTINGS WAS DRAWN: Settings, opened again with no load between, has the line.
                kept = [[S, W, P], [S2, S0]]; // prettier-ignore
                await toSettings(one);
                const now = await until(`Settings with ${P} among its lines`, async () => {
                    const now = await settingsNow(page);
                    return settingsHolds(now, ...kept) ? now : undefined;
                }, SOON).catch(async () => settingsNow(page)); // prettier-ignore
                check(settingsHolds(now, ...kept), `after "Allow" in the bar, Settings (no load between) should list ${kept[0].join(", ")} as "${LISTED} may contact it" and ${kept[1].join(" and ")} as asked and not allowed: after ${SOON / 1000} s it has ${settingsSaid(now)}`);
                const cost = await costs(one, before, { pushes: 0, prompts: 0 }, 'the refusal taken back, and "Allow"');
                return `"Remove" on ${P}: ${settingsSaid(gone)}; the supervisor's list then: ${JSON.stringify(without.map((line) => line.slice(1)))}; back in the app (${backs}), asked on a press: the question came again; "Allow": yes; Settings, no load between: ${settingsSaid(now)}; ${cost}`;
            },
            { fatal: false },
        );

    if (runs(13))
        await step(
            one,
            "13. the same after the tab is loaded anew: read from the supervisor's list",
            async () => {
                const { page } = one;
                await page.reload({ waitUntil: "domcontentloaded" });
                await until("Home again, as the person", async () => (await homeState(page)).account === USER);
                await toSettings(one);
                const now = await until("Settings with its lines and refusals", async () => {
                    const now = await settingsNow(page);
                    return settingsHolds(now, ...kept) ? now : undefined;
                }, SOON).catch(async () => settingsNow(page)); // prettier-ignore
                check(settingsHolds(now, ...kept), `loaded anew, Settings should list ${kept[0].join(", ")} as "${LISTED} may contact it", and ${kept[1].join(", ")} as asked and not allowed: after ${SOON / 1000} s it has ${settingsSaid(now)}`);
                return settingsSaid(now);
            },
            { fatal: false },
        );

    if (runs(14)) {
        visitor = await someone("visitor");
        await step(
            visitor,
            `14. NOBODY SIGNED IN: a visitor at the app's address in Home: "Ask Home" for ${S} is refused in Home's words, no question; the plugin's request is refused by the host; the server hears nothing`,
            async () => {
                const { page } = visitor;
                await page.goto(`${WWW}/`, { waitUntil: "domcontentloaded" });
                await page.goto(`${HOME}/@${APP}/`, { waitUntil: "domcontentloaded" });
                const frame = await until(`${APP}'s page under Home's bar, shown to nobody`, async () => appFrame(visitor));
                await frame.locator("#ask:not([disabled])").waitFor({ state: "visible", timeout: T });
                const who = (await homeState(page)).account;
                check(!who, `the visitor is signed in as ${who}`);
                const mark = server.record.length;
                const asked = await ask(visitor, S);
                check(!asked.bar && asked.state === "refused" && asked.words === "refused: nobody is signed in" && visitor.met.length === 0, asked.bar ? `with nobody signed in, HOME PUT ITS QUESTION for ${S}` : `with nobody signed in the ask should be refused as "nobody is signed in", with no question: the page says ${JSON.stringify([asked.state, asked.words])}, questions drawn: ${JSON.stringify(visitor.met)}`);
                // (The plugin's request. Home gives a visitor's page no host, so the page asks a frame of the supervisor's that it makes itself: its own policy has to let it.)
                const now = await answered(visitor, await pressApp(visitor, "#request", `the app's page: "Contact it" (${S})`), "what became of the plugin's request", 8000).catch(() => undefined);
                const framing = visitor.all.find((line) => line.includes("frame-src"));
                check(now?.what === "request" && now.state === "refused" && now.kind === "not-signed-in" && heard(mark).length === 0, `with nobody signed in the plugin's request should be refused by the host as "not-signed-in", and the server hear nothing: the page says ${now ? requestSaid(now) : `NOTHING in 8 s${framing ? ` (the console: ${framing.slice(0, 220)})` : ""}`}; the server heard ${heardSaid(heard(mark))}`);
                return `"Ask Home": "${asked.words}", no question; the plugin's request: ${now.state} (${now.kind}), "${now.words}"; the server heard nothing`;
            },
            { fatal: false },
        );
    }
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    const people = [one, visitor].filter(Boolean);
    const tag = `[${ENGINE} ${WIDE}x${HIGH}]`;
    // ---- 15. what the person met, counted
    const names = [S, W];
    for (const p of people) {
        const strange = [...new Set(p.outside)].filter((url) => !names.some((host) => url.startsWith(`https://${host}/`)));
        if (strange.length) red(p.tag, `REQUESTS TO A NAME THAT IS NEITHER THE CHAIN'S NOR AN ALLOWED HOST'S: ${strange.slice(0, 5).join(", ")}`);
    }
    const cost = [];
    for (const p of people) cost.push(await tally(p).catch((e) => `${p.label}: not counted: ${e?.message ?? e}`));
    const prompts = one ? one.asked.map((a) => `${a.op}@${a.at}`) : [];
    const met = one?.met ?? [];
    const others = met.filter((what) => !what.startsWith("bar ") && !what.startsWith("sheet "));
    const asks = met.filter((what) => !others.includes(what));
    if (one && promptsOfSignUp !== undefined && prompts.length !== promptsOfSignUp) red(tag, `THE PASSKEY WAS ASKED FOR AFTER THE SIGN-UP: ${prompts.slice(promptsOfSignUp).join(", ")}`);
    // AFTER THE SIGN-UP THE PERSON PAID FOR ONE TRANSACTION, the App Store's "Add" (step 2), and for no other: no answer
    // to a question about a host is one, "Don't allow" and the taking back of it no more than "Allow".
    const afterSignUp = one && pushesOfSignUp !== undefined ? one.pushes.slice(pushesOfSignUp) : [];
    const adds = runs(2) ? 1 : 0;
    if (one && pushesOfSignUp !== undefined && afterSignUp.length !== adds) {
        await Promise.all(afterSignUp.map((x) => x.read)).catch(() => {});
        red(tag, `TRANSACTIONS THE BROWSER PUSHED AFTER THE SIGN-UP: ${afterSignUp.length}, NOT ${adds} (${adds ? 'the App Store\'s "Add" and no other' : "none: the app was not added in this run"}): ${afterSignUp.map((x) => `answered ${outcomeOf(x)}`).join(" | ")}`);
    }
    if (one && !same(asks, expected)) red(tag, `HOME'S QUESTIONS ABOUT HOSTS, AS MET: ${JSON.stringify(asks)}; AS THE WALK'S STEPS EXPECTED THEM: ${JSON.stringify(expected)}`);
    if (visitor?.met.length) red(tag, `HOME PUT A QUESTION TO A VISITOR: ${JSON.stringify(visitor.met)}`);
    await closeBrowser();
    if (proxy?.refused.length) red(tag, `the walk's proxy refused ${proxy.refused.length} request(s): ${proxy.refused.slice(0, 3).join(" | ")}`);
    await proxy?.close().catch(() => {});
    const heardAll = server ? server.record.map((r) => `${r.method} ${r.host}${r.url}`) : [];
    await server?.close().catch(() => {});
    console.log(`${reds.length ? "FAIL" : "ok  "} ${tag} 15. counted: passkey prompts ${prompts.length} (${prompts.join(", ") || "none"}), ${promptsOfSignUp ?? "?"} of them the sign-up's; transactions the person's browser pushed: ${one?.pushes.length ?? "?"}, ${pushesOfSignUp ?? "?"} of them the sign-up's and ${afterSignUp.length} after it (the App Store's "Add": ${adds}); Home's questions about hosts the person met: ${asks.length} (${asks.join(" | ") || "none"}); other questions of Home's: ${others.length ? others.join(" | ") : "none"}; the server heard in all: ${heardAll.length} (${heardAll.join(", ") || "nothing"})${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const line of cost) console.log(`cost ${tag} ${line}`);
    removeRun();
    console.log(`home outside hosts node walk ${ENGINE} ${WIDE}x${HIGH} ${HASHED ? "hashed" : "readable"}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
