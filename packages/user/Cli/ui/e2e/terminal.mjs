// The web terminal (cli.<network>) end to end, in Chromium with a virtual
// passkey against a running node (../../live/demo-chain.sh). What is
// asserted is WHAT THE TERMINAL SHOWS: the text of its screen, read from
// the terminal itself (`window.__cli.text()`), WHEREVER ITS PAGE IS: an app
// is used in Home (gofractally/psibase#2892), so a tab sent to
// cli.<network>/ shows the terminal in Home's frame, at home.<network>/@cli/.
//
//   nobody signed in: the landing screen, as clpsi shows it
//   Sign in from the terminal: the browser's own round, and back
//   the wallet: the SAME cli/cli.wasm clpsi loads (its hash against the
//   file on the wallet's site), the welcome the account's own since its
//   sign-up, a transfer signed
//   Resources (vserver), Profile, Files (upload from the browser's own
//   chooser, list, unpin)
//   Contacts, Accounts, psi: views that keep live queries open (contract 2,
//   gofractally/psibase#3187), psi's countdown moving with no key pressed
//   an app with no terminal view is said to have none
//   Home's home screen: the terminal's icon among the person's apps
//   ANOTHER APP'S ORIGIN that names a view is refused by the supervisor
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   PACKAGES=<build>/share/psibase/packages \
//   node terminal.mjs <port>
//
// Run as it lies in the tree, like the other walks: the sign-in's steps
// (Supervisor ui/e2e/signin-lib.mjs), the app's page wherever it is (Home
// ui/e2e/in-home.mjs), the store's "Add app" (AppStore ui/e2e/
// add-from-link.mjs) and the kind of a name (Tokens ui/e2e/names.mjs) are
// loaded from their own folders, and playwright-core is found from the
// tree's folder upwards. A name given after the port is the account's.
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import zlib from "node:zlib";

process.env.APP = "cli";
const { S, browser, carryOn, check, done, person, port, root, snap, step } = await import("../../../Supervisor/ui/e2e/signin-lib.mjs");
// An app's page wherever it is, for a walk: here, Home's frame of the terminal.
const { appIn } = await import("../../../Home/ui/e2e/in-home.mjs");
// "You were sent a link to @cli. Add it to open the link", answered as a person answers it.
const { addFromLink } = await import("../../../AppStore/ui/e2e/add-from-link.mjs");
// The kind of an account's name, by the tree's codec.
const { kindOf, readableName } = await import("../../../Tokens/ui/e2e/names.mjs");

const CLI = `${S}://cli.${root}`;
// THE ACCOUNT'S NAME IS OF A KIND THAT IS COMPUTED, NEVER LEFT TO THE DRAW (gofractally/psibase#2718). More than half
// of the names this walk drew ("term" and six letters) have NO SHORT NUMBER: the account's number is then a hash of
// the name, and what a service that holds the number writes for it is `#` and thirteen letters, never the name. This
// walk is not about such names: its name is drawn again until its number spells it. It ends in a digit, as a name
// anybody may take does. (A name given is used as it is.) Either way its kind is said in the walk's first line.
const NAME = process.argv[3] ?? readableName("term", "1");
console.log(`the walk's name: ${kindOf(NAME)}`);
const T = 60000;
const p = await person("terminal", true);
// WHERE THE TERMINAL IS, AND WHICH TAB IS THE PERSON'S (gofractally/psibase#3160). Two things this walk had wrong:
//   - IT READ `window.__cli` IN THE TAB. The terminal's page is in Home's frame, and `window.__cli` is that
//     document's: the tab's own document is Home, which has none, and the first step waited for it until it gave up.
//     `appIn(...).asPage()` (in-home.mjs) is the tab, with one difference: what a DOCUMENT answers (`evaluate`, a
//     wait for a function or a selector, a locator, `goto` of the terminal's address) is answered by the terminal's
//     document while the tab shows it, and by the tab's own document otherwise (the sign-in page, the network's
//     front page). The keyboard, the file chooser and a screenshot are the tab's as ever.
//   - IT KEPT THE TAB IT TOOK HERE, at its first line. The shared sign-up steps go on in the vault's window, which
//     is the person's tab from then on (signup-steps.mjs `carryOn`: `p.page = vault`), and the tab the sign-up
//     began in is closed: every step after the sign-in asked a closed tab.
// So `page` is NOT A TAB TAKEN ONCE: each use of it is of the terminal in the tab the person has NOW (`p.page`,
// read at that use).
let shown;
const now = () => (shown?.tab === p.page ? shown : (shown = appIn(p.page, "cli", root).asPage()));
const page = new Proxy(
    {},
    {
        get: (_, name) => {
            const tab = now();
            const value = tab[name];
            return typeof value === "function" ? value.bind(tab) : value;
        },
    },
);

/** The terminal's screen, as text. */
const screen = () => page.evaluate(() => window.__cli?.text() ?? "");
/**
 * THE TERMINAL IS UP, WHEREVER ITS PAGE IS. Asked again each time it is looked for: the document that answers changes
 * while the tab is on its way (the address typed, Home, Home's frame of the terminal), and a wait made once is of
 * the document that was there in that moment. (The terminal draws on a canvas and its page has no words of its own:
 * in-home.mjs's "the app's page has drawn", which reads a page's words, never says yes for it, so its `open` gives
 * up and a `goto` through `page` waits its whole minute.) `between(tab)`: called each time it is not up yet.
 */
const up = async (between) => {
    for (const end = Date.now() + T; ; ) {
        if (await page.evaluate(() => window.__cli?.ready === true).catch(() => false)) return;
        if (Date.now() > end) throw new Error(`the terminal did not come up in ${T} ms; the tab is at ${p.page.url()}`);
        if (between) await between(p.page);
        await p.page.waitForTimeout(150);
    }
};
/** An address typed into the tab: a load that the hand-over to Home takes over is no error. */
const sent = (address) =>
    p.page.goto(address).catch((e) => {
        if (!/interrupted by another navigation|net::ERR_ABORTED|frame was detached/i.test(String(e?.message))) throw e;
    });
/** The terminal's address typed into the tab, and the terminal up. */
const typed = async (address, between) => {
    await sent(address);
    await up(between);
};
/** Waits until the screen shows `what` (a text, a pattern, or a test of the text); the screen then. */
const until = async (what, why, ms = T) => {
    const ok = (text) => (typeof what === "string" ? text.includes(what) : what instanceof RegExp ? what.test(text) : what(text));
    const end = Date.now() + ms;
    let text = "";
    for (;;) {
        text = await screen().catch(() => "");
        if (ok(text)) return text;
        if (Date.now() > end) throw new Error(`the terminal does not show ${why ?? what}:\n${text}`);
        await page.waitForTimeout(150);
    }
};
const key = (k) => page.keyboard.press(k);
const type = (text) => page.keyboard.type(text, { delay: 15 });
/**
 * A key the view takes only when it is at rest (it is reading, or sending a file's pieces, in between): pressed,
 * and pressed again if the screen has not answered in a while, as a person would.
 */
const pressUntil = async (k, what, why) => {
    for (let i = 0; ; ++i) {
        await key(k);
        try {
            return await until(what, why, 8000);
        } catch (e) {
            if (i >= 4) throw e;
        }
    }
};
const bar = async () => (await screen()).split("\n")[0];
const last = async () => (await screen()).split("\n").filter((l) => l.trim()).at(-1) ?? "";
/**
 * A file of the app's site, as the app's package put it there: the bytes in the package the chain was booted
 * from (PACKAGES: <build>/share/psibase/packages). It is what `clpsi` fetches from the site and runs
 * (../../live/both-hosts.sh holds clpsi to the same file, by the hash clpsi keeps what it ran under).
 */
const PACKAGE = { tokens: "Tokens", vserver: "VirtualServer", profiles: "Profiles", ipfs: "Ipfs", www: "Www", contacts: "Contacts", accounts: "Accounts", psi: "Psi" };
// (In the package the file is under `site/` for an app whose site is kept in Files, `data/` for one in `sites`.
// A site kept in Files carries a file that compresses as `<name>.br`, its Brotli stream, and serves it so: the
// FILE is what that decodes to, which is what a browser's fetch hands the terminal and what clpsi decodes and runs.)
const onSite = (app, file) => {
    const psi = `${process.env.PACKAGES}/${PACKAGE[app]}.psi`;
    const names = execFileSync("unzip", ["-Z1", psi], { encoding: "utf8" }).split("\n");
    const name = [`site/${app}/${file}.br`, `site/${app}/${file}`, `data/${app}/${file}`].find((n) => names.includes(n));
    if (!name) throw new Error(`${psi} has no ${file} for ${app}`);
    const bytes = execFileSync("unzip", ["-p", psi, name], { maxBuffer: 64 << 20 });
    return name.endsWith(".br") ? zlib.brotliDecompressSync(bytes) : bytes;
};
const sha = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");
/**
 * WHAT THE LANDING PAGE CALLS EACH APP THIS WALK OPENS. A card shows the app's name, the one the dock shows, and not
 * its account's ("a person reads the name": Www's terminal view): the wallet is found as a person finds it, by
 * "Wallet". (The bar over an app's own screen still says its account, `clpsi  tokens`.) An app that describes no
 * card of its own is listed by its account's name: `accounts`, `psi`.
 */
const CALLED = { tokens: "Wallet", vserver: "Resources", profiles: "Profile", ipfs: "Files", contacts: "Contacts", accounts: "accounts", psi: "psi" };
/** The number of an app's card on the landing page: the line that is the mark, a number and the app's name. */
const cardOf = async (app) => {
    const text = await screen();
    const card = new RegExp(`^(?:\\S )?(\\d+) {2}${CALLED[app]}(?: {2,}.*)?$`);
    const n = text
        .split("\n")
        .map((l) => card.exec(l.trim())?.[1])
        .find(Boolean);
    if (!n) throw new Error(`the landing page lists no "${CALLED[app]}" (${app}):\n${text}`);
    return n;
};
/** From wherever the terminal is: the landing page, then the app's card by its number. */
const open = async (app, shows) => {
    await home();
    await key(await cardOf(app));
    await until((t) => t.split("\n")[0].includes(`clpsi  ${app}`), `${app} in front`);
    return until(shows, `${app}'s screen`);
};
const home = async () => {
    if (!(await bar()).includes("clpsi  www")) await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  www") && /Your apps|Apps on this network/.test(t), "the landing page");
};

await step(p, "nobody signed in: the landing screen as clpsi shows it, inside clpsi's frame", async () => {
    await typed(`${CLI}/`);
    const text = await until((t) => t.includes("Sign in") && t.includes("Create an account"), "the landing page");
    const lines = text.split("\n");
    check(/^ clpsi {2}www │ not signed in @ /.test(lines[0]) && lines[0].includes(root), `the title bar: ${lines[0]}`);
    check(text.includes("a psibase network") && text.includes("▸ Sign in") && text.includes("Create an account"), "the landing page's rows");
    check((await last()).includes("Ctrl-C leaves"), `the status bar: ${await last()}`);
    await snap(p, "landing-signed-out");
    return lines[0].trim();
});

await step(p, "Sign in, from the terminal: the browser's own round, with a passkey, and back to the terminal as that account", async () => {
    await key("Enter");
    // (THE SIGN-IN PAGE IS THE TAB'S OWN DOCUMENT, and is waited for in the tab. Asked through `page` in the moment
    // before the tab leaves Home, the wait is of the terminal's frame, which goes with Home.)
    await page.tab.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.tab.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    // AS FAR AS HOME, where a sign-up lands. The shared steps wait for a tab AT the host they are told, and the
    // terminal's own address is not where a tab ends on a network that shows the terminal in Home: its address is
    // typed here, and the terminal is waited for where it is shown.
    await carryOn(p, NAME, { host: `home.${root}` });
    // THE TERMINAL IS NOT ON A NEW ACCOUNT'S DOCK, and Home opens only an app that is: its address ends at the App
    // Store's page of it, "You were sent a link to @cli. Add it to open the link". "Add app" is pressed there, once,
    // and Home then opens the link by itself.
    await typed(`${CLI}/`, addFromLink("cli", root));
    const text = await until((t) => t.includes(`signed in as ${NAME}`) && t.includes("Your apps"), "the landing page, signed in");
    check((await bar()).includes(`│ ${NAME} @ ${root}`), `the title bar: ${await bar()}`);
    // No key and no token is the page's: nothing of either is in what a page can read.
    const kept = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
    check(!/PRIVATE KEY|"token"|Bearer /i.test(kept), `the page holds a credential: ${kept.slice(0, 200)}`);
    await snap(p, "landing-signed-in");
    return text.split("\n").filter((l) => /^\s*.? ?\d {2}/.test(l)).map((l) => l.trim().replace(/\s+/g, " ")).join(" | ");
});

await step(p, "the wallet opens from its card, and its view is the file on the wallet's site, byte for byte", async () => {
    const text = await open("tokens", (t) => /psi/.test(t) && /Balances/i.test(t));
    const ran = await page.evaluate(() => window.__cli.views.tokens);
    const site = sha(onSite("tokens", "cli/cli.wasm"));
    check(ran === site, `the terminal ran ${ran}, the site serves ${site}`);
    check((await last()).includes("Esc back  F1 or ^G home  Ctrl-C leaves"), `the status bar: ${await last()}`);
    await snap(p, "wallet");
    return `sha256 ${site.slice(0, 16)}… ; ${text.split("\n").find((l) => /psi/.test(l))?.trim().replace(/\s+/g, " ")}`;
});

await step(p, "the welcome payment is the account's own from the sign-up: 100.0000 psi on Balances, nothing held for it, and nothing on the Waiting screen", async () => {
    // SINCE THE SIGN-UP TAKES THE GIFT (gofractally/psibase#2532): the account's first transaction, signed in the
    // vault's window, accepts the network's token and takes the invite's 100.0000. Nothing is left for the terminal
    // to claim, and this step no longer claims: it reads what the wallet says of a new account. Its row: 100.0000
    // its own, nothing held for it, nothing held by it.
    const own = /^\s*psi +100\.0000 +0\.0000 +0\.0000\s*$/m;
    const text = await until((t) => own.test(t), "psi: 100.0000 the account's own, nothing held for it", 90000);
    // The Waiting screen says so in its own words.
    await key("2");
    await until("Nothing waits: no transfer to accept", "the Waiting screen with nothing on it");
    await key("1");
    await until((t) => own.test(t), "Balances again");
    await snap(p, "wallet-own");
    return own.exec(text)[0].trim().replace(/\s+/g, " ");
});

await step(p, "a transfer from the terminal: `:send prod 1.25 psi from the web terminal`, signed where every page's is", async () => {
    await key(":");
    await type("send prod 1.25 psi from the web terminal");
    await key("Enter");
    const text = await until(/Sent 1\.2500 psi to @?prod/, "the receipt", 90000);
    await key("1");
    await until(/98\.7500/, "the balance after it", 60000);
    await snap(p, "wallet-sent");
    return text.split("\n").find((l) => /Sent 1\.2500/.test(l))?.trim();
});

await step(p, "F1 is the terminal's own: home, and back to the wallet as it was left; Esc at an app's top level leaves it", async () => {
    await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  www") && t.includes("Your apps"), "the landing page");
    check((await last()).includes("F1 back to tokens"), `the status bar: ${await last()}`);
    await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  tokens") && /98\.7500/.test(t), "the wallet again");
    await key("Escape");
    await until((t) => t.split("\n")[0].includes("clpsi  www"), "the landing page after Esc");
});

await step(p, "Resources (vserver): the account's fuel, what the network charges now, and the transfer's charge", async () => {
    const text = await open("vserver", (t) => t.includes("Your resources") && /Fuel\s+\S+ of \S+/.test(t) && t.includes("What the network charges now"));
    check(/Network\s+\S+ per /.test(text) && /CPU\s+\S+ per /.test(text) && /Storage\s+\S+ per 1\.0 KiB/.test(text), `the prices:\n${text}`);
    const charged = await until((t) => t.includes("Your last transactions"), "the statement");
    check(sha(onSite("vserver", "cli/cli.wasm")) === (await page.evaluate(() => window.__cli.views.vserver)), "the view is not the site's file");
    // What the fuel is kept at is the person's own setting ON THE DEVICE: the form, kept as it is, and the view says
    // in words that nothing was sent.
    await key("t");
    await until((t) => t.includes("Auto-fill (on / off)") && t.includes("Fill when below (percent, 1 to 100)"), "the form");
    await key("Enter");
    const after = await until("Kept on this device. No transaction was sent.", "the setting kept", 90000);
    // "Fill it now" is the wallet's transfer in the resource app's transaction: it crosses apps, which needs the
    // user's confirmation, and the browser's host cannot ask for one yet (as on every page): declined, in words.
    await key("f");
    await until(/Not done: you did not approve it|Filled {2}·|Nothing to fill/, "the fill's outcome", 90000);
    await snap(p, "resources");
    return `${text.split("\n").find((l) => /Fuel /.test(l))?.trim()} ; ${after.split("\n").find((l) => l.includes("No transaction was sent"))?.trim()} ; rows of charges: ${charged.split("\n").filter((l) => /^\s+#\d+/.test(l)).length}`;
});

await step(p, "Profile: the account's profile, and a display name saved from the terminal (a signed transaction)", async () => {
    await open("profiles", (t) => t.includes("Your profile") && t.includes(`Account        ${NAME}`));
    check(sha(onSite("profiles", "cli/cli.wasm")) === (await page.evaluate(() => window.__cli.views.profiles)), "the view is not the site's file");
    await key("e");
    await until("Tab the other field", "the form's keys on the status bar");
    await type("Web Terminal");
    await key("Enter");
    const text = await until((t) => /^\s*Saved\s*$/m.test(t) && /Display name {3}Web Terminal/.test(t), "the saved name", 90000);
    await snap(p, "profile");
    return text.split("\n").find((l) => /Display name/.test(l))?.trim().replace(/\s+/g, " ");
});

await step(p, "Files (ipfs): a file from the browser's own chooser is uploaded, listed, and unpinned", async () => {
    await open("ipfs", (t) => /no files yet|Your files|↑↓ Enter open/i.test(t));
    check(sha(onSite("ipfs", "cli/cli.wasm")) === (await page.evaluate(() => window.__cli.views.ipfs)), "the view is not the site's file");
    await until((t) => t.split("\n").at(-1).includes("u upload") || /u upload/.test(t), "the view's keys on the status bar");
    // The terminal's own question, in its own colour, before any chooser: who asks is said.
    const asked = await pressUntil("u", "ipfs asks for files of yours", "the terminal's own question");
    check(asked.includes("clpsi asks, for the app ipfs") && asked.includes("▶ 1. Choose files"), `the question:\n${asked}`);
    // THE BROWSER HANDS ITS CHOOSER TO THE WALK ONLY ONCE THE PROCESS OF THE DOCUMENT THAT OPENS IT HAS BEEN TOLD TO, and
    // Playwright tells it when the wait below starts, without waiting to be answered. Enter sent in the same moment is
    // at times taken there first: the browser then raises its own chooser, which a headless browser closes at once
    // with nothing chosen, and no event ever comes. So the terminal's document is asked one thing (its screen) after
    // the wait has started and before Enter: what a document is asked it takes in order, and when it has answered,
    // it has been told.
    const [chooser] = await Promise.all([page.waitForEvent("filechooser", { timeout: T }), screen().then(() => key("Enter"))]);
    await chooser.setFiles([{ name: "hello.txt", mimeType: "text/plain", buffer: Buffer.from("hello from the web terminal\n".repeat(20)) }]);
    await until(/hello\.txt/, "the chosen file, before it is uploaded");
    await until(/Enter:? upload/i, "what the upload costs", 60000);
    await key("Enter");
    const listed = await until((t) => /hello\.txt/.test(t) && !/reading|ready /.test(t) && /stored|560 B|hello\.txt +\d/.test(t), "the file in the list", 120000);
    await snap(p, "files-uploaded");
    const row = listed.split("\n").find((l) => /hello\.txt/.test(l))?.trim().replace(/\s+/g, " ");
    // Unpin it: what comes back is said first, then it leaves the list.
    await until((t) => !/Uploading 1 file/.test(t), "the upload done", 120000);
    await pressUntil("x", "u: unpin", "what unpinning gives back");
    await key("u");
    await until(/"hello\.txt" left your files/, "the file gone from the list", 120000);
    return `${row} ; then unpinned`;
});

await step(p, "Contacts: the account's contacts, and one added from the terminal, in the list with no key pressed after it is saved", async () => {
    // WHAT THIS VIEW SHOWS IS WHAT ITS LIVE QUERIES ANSWER (gofractally/psibase#3187): how many contacts there are,
    // and the list. Nothing is read again by the view after a change: its plugin answers the open queries anew.
    await open("contacts", (t) => /Your contacts {3}0 contacts · kept on this device only/.test(t));
    check(sha(onSite("contacts", "cli/cli.wasm")) === (await page.evaluate(() => window.__cli.views.contacts)), "the view is not the site's file");
    await key("a");
    await until((t) => t.includes("Add a contact") && t.includes("Tab the next field"), "the form, and its keys on the status bar");
    await type("prod");
    await key("Tab");
    await type("the producer");
    await key("Enter");
    const text = await until((t) => /Your contacts {3}1 contact · kept on this device only/.test(t) && /^\s*.?\s*the producer\s+prod\b/m.test(t), "the contact in the list, and the count that says it", 90000);
    await snap(p, "contacts");
    return text.split("\n").find((l) => /the producer/.test(l))?.trim().replace(/\s+/g, " ");
});

await step(p, "Accounts: the account as it is signed in, and its Services tab by a key", async () => {
    // (FOR AN ACCOUNT THAT NOTHING ASKS AND THAT TRUSTS NO APP THIS VIEW SHOWS THE SAME BEFORE ITS LIVE QUERIES ARE
    // ANSWERED AS AFTER. The step shows that the view runs here, a module of contract 2, as the account, and takes
    // keys; that a live query is answered, and answered anew, is Contacts' step and Profile's.)
    await open("accounts", (t) => t.includes(`@${NAME}`) && /^\s*Signed in\s*$/m.test(t) && t.includes("[Profile]"));
    check(sha(onSite("accounts", "cli/cli.wasm")) === (await page.evaluate(() => window.__cli.views.accounts)), "the view is not the site's file");
    await key("ArrowRight");
    const text = await until((t) => t.includes("[Services]") && t.includes("Apps you always trust") && t.includes("No app is trusted."), "the Services tab, and the apps the account trusts");
    await snap(p, "accounts");
    return ["[Services]", "No app is trusted."].map((w) => text.split("\n").find((l) => l.includes(w))?.trim().replace(/\s+/g, " ")).join(" ; ");
});

await step(p, "psi: the closing that is open, and its countdown moving with no key pressed (the view's own timer)", async () => {
    // (ON A CHAIN WHERE PSI WAS STARTED ON A TEST CALENDAR, tools/landing/psi-setup.sh: a closing every ten minutes,
    // so what is left is said in minutes and seconds. Where psi was not started the view says so and this step fails.)
    const closes = /Bond pools {3}close \d{4}-\d\d-\d\d \d\d:\d\d UTC, (in \d+m \d\ds|in \d+s|now)/;
    const text = await open("psi", (t) => closes.test(t));
    check(sha(onSite("psi", "cli/cli.wasm")) === (await page.evaluate(() => window.__cli.views.psi)), "the view is not the site's file");
    // NOTHING IS PRESSED FROM HERE ON. A view has no clock of its own running: it asks the terminal to wake it
    // (`term.wake`), reads the time when it is told `tick`, and asks again. What is left is read four times, each
    // reading another than the one before it: three ticks at least.
    const seen = [closes.exec(text)[1]];
    while (seen.length < 4) {
        const moved = await until((t) => (closes.exec(t)?.[1] ?? seen.at(-1)) !== seen.at(-1), `the countdown moving on from "${seen.at(-1)}" with no key pressed`, 20000);
        seen.push(closes.exec(moved)[1]);
    }
    await snap(p, "psi");
    return seen.join(" → ");
});

await step(p, "an app with no view for a terminal is said to have none: no silent fallback", async () => {
    await typed(`${CLI}/?open=explorer`);
    await until("explorer has no view for a terminal", "the sentence on the terminal's own bar");
});

await step(p, "Home's home screen shows the terminal among the apps of the person who added it, and its icon leads to it", async () => {
    // (WHERE A PERSON FINDS THEIR APPS IS HOME'S HOME SCREEN. The network's front page is the same page for
    // everyone and lists no apps of the person's: the tile this step pressed there is gone.) The bar's first
    // button, "Home" in what drops down, and the terminal's icon among the others.
    const tab = page.tab;
    await tab.click("#net");
    await tab.waitForSelector("#panel-net.open", { timeout: T });
    await tab.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    // A NEW ACCOUNT IS GREETED THE FIRST TIME HOME'S OWN PAGE IS IN FRONT, and this person went straight to the
    // terminal after the sign-up: Profile's page of the welcome ("Add a name and a picture, or skip this") comes
    // before the home screen, and is answered "Not now". (A Home that had not yet kept the welcome when the
    // terminal's address was typed shows the home screen at once: which of the two came is said in the step's line.)
    const notNow = tab.frameLocator('#stage > iframe[data-app="profiles"]').locator("#skip");
    const first = await Promise.race([
        tab.waitForSelector("#desktop:not([hidden])", { timeout: T }).then(() => "the home screen at once"),
        notNow.waitFor({ state: "visible", timeout: T }).then(() => 'the welcome first, answered "Not now"'),
    ]);
    if (first.startsWith("the welcome")) {
        await notNow.click({ timeout: T });
        await tab.waitForSelector("#desktop:not([hidden])", { timeout: T });
    }
    const icon = tab.locator('#track .slot[data-key="cli"] .launch');
    await icon.waitFor({ state: "visible", timeout: T });
    const box = await icon.boundingBox();
    const size = tab.viewportSize();
    check(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= size.width && box.y + box.height <= size.height, `the terminal's icon is not in view: ${JSON.stringify(box)} in ${JSON.stringify(size)}`);
    const said = (await icon.innerText()).replace(/\s+/g, " ").trim();
    check(/Terminal/.test(said), `the icon: ${said}`);
    await icon.click();
    // THE TERMINAL IS IN FRONT: the tab's address says which app is. (The terminal's frame is kept while Home's own
    // page or another app is in front, and would answer from there: that it answers is not that it is shown.)
    await tab.waitForURL((at) => at.host === `home.${root}` && at.pathname.startsWith("/@cli/"), { timeout: T });
    await up();
    await until((t) => t.includes(`signed in as ${NAME}`), "the terminal, as the same account");
    return `${first}; the icon: ${said}`;
});

await step(p, "REFUSED: a page of ANOTHER APP'S ORIGIN that names the app it is a view of is served nothing by the supervisor", async () => {
    // THE WALLET'S PAGE (an app's origin, shown in Home's frame as every app's is) frames the supervisor's host as an
    // app's page may, and asks as the terminal page does: it names an app it would be the view of. The same page
    // asking as itself IS served: the frame answers. (ASKED FROM A PAGE WHOSE POLICY LETS IT FRAME THE SUPERVISOR.
    // The network's front page, which this step asked from, forbids itself every frame: the browser stopped the
    // question there, the supervisor never heard it, and the step waited without end for an answer.)
    const wallet = appIn(page.tab, "tokens", root);
    await sent(`${S}://tokens.${root}/`);
    const asker = await wallet.shown();
    const heard = await asker.evaluate(
        ({ origin }) =>
            new Promise((resolve) => {
                const frame = document.createElement("iframe");
                frame.src = `${origin}/host.html`;
                frame.style.display = "none";
                const got = { ready: false, named: [], own: [] };
                // (A frame that never says it is ready is said so below, not waited for without end.)
                const never = setTimeout(() => resolve(got), 20000);
                window.addEventListener("message", (event) => {
                    if (event.source !== frame.contentWindow || event.origin !== origin) return;
                    const data = event.data;
                    if (data?.type === "CLIENT_HOST_READY") {
                        got.ready = true;
                        clearTimeout(never);
                        const post = (channel, more) => frame.contentWindow.postMessage({ type: "CLIENT_PLUGIN_REQUEST", channel, ...more }, origin);
                        post("named", { action: "open", view: "ipfs" });
                        post("named", { action: "call", id: 1, method: "figures", args: "{}" });
                        post("named", { action: "view-module", id: 2 });
                        post("own", { action: "open" });
                        post("own", { action: "view-module", id: 3 });
                        post("own", { action: "views", id: 4, apps: ["ipfs", "tokens"] });
                        setTimeout(() => resolve(got), 6000);
                    } else if (data?.type === "CLIENT_PLUGIN_MESSAGE") got[data.channel]?.push(data.payload);
                });
                document.body.appendChild(frame);
            }),
        { origin: `${S}://supervisor.${root}` },
    );
    check(heard.ready, `the supervisor's host never said it was ready to the wallet's page (at ${wallet.at()?.href}): nothing was asked`);
    check(heard.named.length === 0, `the channel that named a view was answered: ${JSON.stringify(heard.named).slice(0, 300)}`);
    check(heard.own.some((m) => m.kind === "state" && m.state.service === "tokens"), `the page's own channel was not served: ${JSON.stringify(heard.own).slice(0, 300)}`);
    const module = heard.own.find((m) => m.kind === "view-module");
    check(module && module.ok === false, `another app's page was given a terminal view: ${JSON.stringify(module).slice(0, 200)}`);
    const views = heard.own.find((m) => m.kind === "views");
    check(views && views.apps.length === 0, `another app's page was told which apps have views: ${JSON.stringify(views)}`);
    return `asked from ${wallet.at()?.host}; named: nothing; own: ${heard.own.map((m) => m.kind).join(", ")}`;
});

await done(`account: ${NAME}`);
