// THE ETHEREUM BRIDGE'S TERMINAL VIEW BESIDE ITS PAGE. `clpsi open eth` (../cli) and the page (../site) are two
// views of the same client plugin's live queries: what is asked for in one shows in the other, open and only
// looked at, with nothing pressed there. Modelled on packages/user/Profiles/ui/e2e/terminal.mjs.
//
// IT IS A PART OF THE APP'S WALK, NOT A WALK OF ITS OWN: tests/browser.mjs calls it with the person the walk signed
// up, on the chain tools/check-app booted (tests/walk.sh copies this file beside browser.mjs). It needs that
// browser: the account's key is handed to the terminal by the Vault's cli-login page, in the browser that holds
// the account's passkey.
//
//   `signedIn`, EARLY, before the app's page is opened:
//   1. the terminal: clpsi with A SCRATCH HOME OF ITS OWN, a new directory under /tmp (a short path: a UNIX
//      socket's path is at most 104 bytes on macOS), NEVER ~/.clpsi (the walk stops before clpsi is run if the
//      directory is under the home of whoever runs it); its vault's password is made here, kept in a file there
//      and never printed. `clpsi open` asks to sign in with the browser; its link is opened IN THE TAB THE PERSON
//      IS ON, the name and the code are typed on the Vault's page, and the terminal is then signed in as the
//      account. The tab goes back to Home.
//
//   `coinsInTheTerminal` and `coinAskedInTheTerminal`, IN THE MONEY FLOW, with the app's page open in Home:
//   a. THE PAGE TO THE TERMINAL: after a coin's withdrawal was asked for on the page, `clpsi open eth --headless`
//      lists every coin of the bridge on its first screen, each by the label the page shows it by, with what is
//      held of it, what is in the vault of it and what of that is locked IN THE COIN'S OWN PLACES; and its
//      Activity (4) lists the request, of that coin;
//   b. THE TERMINAL TO THE PAGE: a withdrawal of another coin is asked for in the terminal view (3, Down to the
//      coin, w, the address, the amount); the open page, with nothing pressed in it and not loaded anew, shows
//      the row, of that coin.
//
//   `depositNamedInTheTerminal` and `broughtOverInTheTerminal`, IN THE PART WHERE SHE BRINGS HER OWN DEPOSITS
//   OVER, with the app's page open in Home:
//   c. A DEPOSIT NAMED IN THE TERMINAL BY ITS HASH: the terminal has no vault and sends no deposit, so the deposit
//      is one she sent from the page's Wallet; to the terminal it is a deposit "sent from any wallet", named by
//      its Ethereum transaction's hash. The terminal's list of outside hosts is its own (the page's is the
//      browser's): the development node's https front is allowed for the app with clpsi's own command, `clpsi
//      outside allow eth <host>`. In the terminal view, on Deposit (2): n and e name her Ethereum node and her
//      beacon node (that front, for both); h takes the hash, and the deposit is read and listed with its proof
//      ready and what the key will send. NOTHING IS PUBLISHED: the open page's rows are what they were.
//   d. LATER, BROUGHT OVER FROM THE TERMINAL: the view is opened again. Its list is the terminal's own device's:
//      the deposit is there, final on Ethereum, and its proof is not (a proof is not kept); r reads again and the
//      proof is ready; o publishes it, signed by the terminal's key for the account, and its line says credited.
//      The open page, with nothing pressed in it and not loaded anew, shows the deposit under way as credited,
//      and what is held.
//
//   `besideThePage`, LATE, with the app's page open in Home:
//   2. `clpsi open eth --headless` is dumped: it says who is signed in, and what is in the vault and what is
//      locked are the page's own figures; and of the account's own Ethereum wallet it says its ONE LINE, in the
//      plugin's words: a terminal has no vault, so the addresses and coins are in the browser;
//   3. THE TERMINAL TO THE PAGE: a withdrawal is asked for in the terminal view (3, w, the address, the amount);
//      the open page, with nothing pressed in it and not loaded anew, shows the row and what is locked;
//   4. THE PAGE TO THE TERMINAL: with the terminal view open on its first screen (dumped each second, NO KEY SENT
//      to it), that row's Cancel is pressed on the page; a dump shows what is locked back where it was.
//
// The terminal's broker and vault are stopped when the walk ends, however it ends. Its home is left for a look.
//
// WHY THE PERSON'S OWN TAB, AND WHY EARLY. Chromium's virtual passkey device is one page's (Home's e2e lib.mjs),
// and a second tab given a device with a copy of the passkey is asked by the Vault's page for "your passkey's
// password": the copy does not carry what the passkey was made with. So the link is opened in the tab that made
// the passkey, which unloads what that tab shows: it is done before the app's page is opened, and the page then
// stays open, never loaded anew, to the end of the terminal's part. An account made with a secret key (the
// walk's way in WebKit) has no passkey to hand a key over with: the walk says this part was not run.
import { execFile, execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const T = 60000;
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
/** The terminal view's one line of the account's own Ethereum wallet: the plugin's words for a client with no vault. */
const NO_VAULT = "A terminal has no vault: your own Ethereum addresses and coins are in the browser.";
const SCREEN = ["--headless", "--size", "120x34"];
/** The screens a headless run wrote, one for each `dump`. */
const dumps = (out) => out.split("----\n").slice(0, -1);
/** A figure of the terminal's first screen ("In the vault      0.00200000 ETH"), as a number. */
const figure = (screen, label) => {
    const found = new RegExp(`${label}\\s+(\\d+\\.\\d+) ETH`).exec(screen ?? "");
    return found ? Number(found[1]) : undefined;
};
/**
 * A coin's line among the first screen's Coins, by its label: what is held of it, what is in the vault of it and
 * what of that is locked, each AS WRITTEN (the coin's own places are part of what is held to).
 */
const coinLine = (screen, label) => {
    const parts = (screen ?? "")
        .split("\n")
        .map((line) => line.trim().split(/\s+/))
        .find((line) => line[0] === label && line.length === 4);
    return parts ? { held: parts[1], reserve: parts[2], locked: parts[3] } : undefined;
};
const until = async (check, what, fn, ms = T, every = 150) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await fn();
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await new Promise((resolve) => setTimeout(resolve, every));
    }
};

/** clpsi with a scratch home of its own. Nothing of the home of whoever runs the walk is read or written. */
const terminal = ({ program, root, ca }) => {
    const home = fs.mkdtempSync("/tmp/etht-");
    if (fs.realpathSync(home).startsWith(fs.realpathSync(os.homedir()) + path.sep) || path.basename(home) === ".clpsi") throw new Error(`the terminal's home ${home} is under ${os.homedir()}`);
    const env = { PATH: process.env.PATH, HOME: home, CLPSI_HOME: home, CLPSI_NO_BROWSER: "1", CLPSI_PASSPHRASE_STORE: "file", CLPSI_LOG: path.join(home, "dev.log"), CLPSI_SIGNIN_LINK_FILE: path.join(home, "link.txt") };
    const node = ["-a", `https://${root}`, "--ca", ca];
    const running = new Set();
    /** One command, to its end. */
    const run = (args, input) =>
        new Promise((resolve) => {
            const child = execFile(program, [...node, ...args], { env, timeout: 200000 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), err: String(err) }));
            child.stdin.end(input ?? "");
        });
    /** One command left running: what it has written so far, and its end. */
    const start = (args) => {
        const child = spawn(program, [...node, ...args], { env, stdio: ["ignore", "pipe", "pipe"] });
        const it = { child, out: "", err: "", code: undefined };
        it.done = new Promise((resolve) => child.on("exit", (code) => resolve((it.code = code ?? 1))));
        child.stdout.on("data", (d) => (it.out += d));
        child.stderr.on("data", (d) => (it.err += d));
        running.add(child);
        return it;
    };
    const stop = () => {
        for (const child of running) child.kill();
        for (const which of ["broker", "vault"])
            try {
                execFileSync(program, [...node, which, "stop"], { env, timeout: 15000, stdio: "ignore" });
            } catch {
                /* it was not running */
            }
    };
    process.on("exit", stop);
    return { home, env, run, start, view: (keys) => run(["open", "eth", ...SCREEN, "--keys", keys]) };
};

/**
 * THE TERMINAL, SIGNED IN AS THE ACCOUNT (one step). `w`: `a` (the walk's person: the tab they are on holds the
 * passkey), `step`, `check`, `root`, `name`, `home` (Home's address, where the tab is left). Answers the terminal.
 */
export const signedIn = async (w) => {
    const { a, step, check, root, name } = w;
    const t = terminal({ program: process.env.CLPSI, root, ca: process.env.PSIBASE_CA });
    await step(a, `the terminal: clpsi with a scratch home of its own under /tmp (never ~/.clpsi) asks to sign in with the browser; its link is opened in the tab that holds the passkey, ${name} and the terminal's code are typed on the Vault's page, and the terminal is signed in as ${name}`, async () => {
        t.password = `walk ${Math.random().toString(36).slice(2)} ${Math.random().toString(36).slice(2)}`;
        const set = await t.run(["vault", "unlock", "--password-stdin"], t.password + "\n");
        const locked = await t.run(["vault", "lock"]);
        check(set.code === 0 && locked.code === 0, `the terminal's vault: password chosen (exit ${set.code}: ${words(set.err).slice(-200)}), locked (exit ${locked.code})`);
        const asking = t.start(["open", ...SCREEN, "--keys", `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${name} Enter until:Type_it_there dump until:taken_in dump`]);
        await until(check, "the terminal's sign-in screen and its link", async () => {
            check(asking.code === undefined, `the terminal ended (exit ${asking.code}) before it asked: ${words(asking.out + asking.err).slice(-400)}`);
            return asking.out.includes("----\n") && fs.existsSync(t.env.CLPSI_SIGNIN_LINK_FILE) && fs.readFileSync(t.env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n").length >= 2;
        });
        const [link, code] = fs.readFileSync(t.env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n");
        const before = new Set(a.context.pages());
        const tab = a.page;
        await tab.goto(link);
        await tab.waitForSelector("#view-start:not([hidden]) #cl-name", { timeout: T });
        await tab.fill("#cl-name", name);
        await tab.fill("#cl-code", code);
        await tab.waitForSelector("#cl-approve:not([disabled])", { timeout: T });
        await tab.click("#cl-approve");
        // FAULT CAUGHT: a tab that does not hold the passkey itself (a copy of it): the Vault's page asks for
        // "your passkey's password", and the terminal is told nothing.
        const vault = await until(
            check,
            "the Vault's page to finish",
            async () => {
                const says = words(await tab.locator("main").innerText().catch(() => ""));
                check(!/passkey's password/i.test(says), `the Vault's page asks: "${says.slice(0, 200)}"`);
                if (/signed in as|not signed in/i.test(says)) return says;
                if (await tab.locator("#act:not([hidden])").isVisible().catch(() => false)) await tab.click("#act").catch(() => {});
            },
            90000,
        );
        const end = await Promise.race([asking.done, new Promise((resolve) => setTimeout(() => resolve("still running"), 100000))]);
        check(end === 0, `the terminal after the browser's answer (exit ${end}): "${words(dumps(asking.out).slice(1).join(" ")).slice(-300)}" ${words(asking.err).slice(-300)}; the Vault's page said "${vault.slice(0, 200)}"`);
        const unlocked = await t.run(["vault", "unlock", "--password-stdin"], t.password + "\n");
        const chosen = await t.run(["open", ...SCREEN, "--keys", "until:Create_an_account Enter until:its_key_is_in_this_terminal Down Enter wait:6000 dump"]);
        const who = await t.run(["whoami"]);
        check(words(who.out).includes(`${name} on`), `the terminal is not signed in as ${name} (vault unlocked: exit ${unlocked.code}); whoami: "${words(who.out + who.err)}"; its screen: ${words(chosen.out + chosen.err).slice(-500)}`);
        // (The tab the Vault's page opened to tell the terminal is closed; the person's tab goes back to Home.)
        for (const opened of a.context.pages()) if (!before.has(opened)) await opened.close().catch(() => {});
        await tab.goto(`${w.home}/`);
        await tab.waitForFunction((who) => window.__home?.account === who, name, { timeout: T });
        return `whoami: "${words(who.out)}"; the Vault's page said "${vault.slice(0, 60)}…"; the terminal's home is ${t.home}`;
    });
    return t;
};

/**
 * A COIN'S WITHDRAWAL ASKED ON THE PAGE, SEEN IN THE TERMINAL VIEW (one step). `t`: the terminal `signedIn`
 * answered. `w`: `a`, `step`, `check`, `name`, `unreloaded()`. `coins`: each coin's label and its three figures as
 * the terminal writes them. `asked`: the request, as Activity writes its amount ("3.00000000 eth.#7").
 */
export const coinsInTheTerminal = async (t, w, coins, asked) => {
    const { a, step, check, name } = w;
    await step(a, `A MOVE OUT OF A COIN ASKED ON THE PAGE shows in the terminal view: clpsi open eth lists every coin of the bridge on its first screen by the label the page shows it by, each figure with the coin's own places (${coins.map((coin) => `${coin.label}: ${coin.held} held, ${coin.reserve} in the vault, ${coin.locked} locked`).join("; ")}); and its Activity lists the request, ${asked}, as queued`, async () => {
        await t.run(["vault", "unlock", "--password-stdin"], t.password + "\n");
        const shown = await t.view(`until:Signed_in_as until:In_the_vault ${coins.map((coin) => `until:${coin.label} until:${coin.held}`).join(" ")} dump 4 until:${asked.replaceAll(" ", "_")} dump`);
        const [first, activity] = dumps(shown.out);
        check(shown.code === 0 && first && activity, `clpsi open eth ended with ${shown.code}: ${words(shown.out + shown.err).slice(-600)}`);
        // FAULT CAUGHT: the terminal view showing ETH alone; a coin's figures with ETH's places; a coin called by
        // what its contract says of itself.
        for (const coin of coins) {
            const line = coinLine(first, coin.label);
            check(line && line.held === coin.held && line.reserve === coin.reserve && line.locked === coin.locked, `of ${coin.label} the terminal's first screen says ${JSON.stringify(line)}, not ${JSON.stringify({ held: coin.held, reserve: coin.reserve, locked: coin.locked })}: ${words(first).slice(0, 900)}`);
        }
        const row = activity.split("\n").find((line) => line.includes(asked));
        check(row && /\bqueued\b/.test(row), `the terminal's Activity says of ${asked}: ${JSON.stringify(words(row ?? ""))}; its screen: ${words(activity).slice(0, 900)}`);
        await w.unreloaded();
        return `Activity: "${words(row)}"`;
    });
};

/**
 * A COIN'S WITHDRAWAL ASKED IN THE TERMINAL VIEW, SEEN ON THE OPEN PAGE (one step). `w`, as for `besideThePage`
 * (`rows()`, `presses()`, `unreloaded()`). `coin`: its `label`; `down`, how many coins are above it in the
 * terminal's list; `to` (0x and 40 digits); `amount`; `row`, the page's words for the request ("Move out 200
 * eth.usdt").
 */
export const coinAskedInTheTerminal = async (t, w, coin) => {
    const { a, step, check } = w;
    await step(a, `A MOVE OUT OF ${coin.label} ASKED IN THE TERMINAL VIEW (3, Down to the coin, w, the address, ${coin.amount}, Enter) shows in the open page WITH NOTHING PRESSED there and no reload: her row, of that coin, waiting for a batch with Cancel`, async () => {
        const rowsBefore = await w.rows();
        const pressesBefore = w.presses();
        const began = Date.now();
        const label = coin.label.replaceAll(" ", "_");
        const asked = await t.view(`until:Signed_in_as 3 until:Withdraw_eth: until:${label} ${"Down ".repeat(coin.down)}until:Withdraw_${label}: w until:To_(0x text:${coin.to} Enter until:Amount_of_${label} text:${coin.amount} Enter until:The_withdrawal_is_asked_for dump`);
        const said = Date.now();
        check(asked.code === 0, `the terminal's withdrawal ended with ${asked.code}: ${words(asked.out + asked.err).slice(-600)}`);
        // FAULT CAUGHT: the terminal's withdrawal sent with ETH's token (the page's row would be of eth, at another
        // scale); the page showing only what was asked for in it.
        const want = JSON.stringify([`${coin.row} | waiting for a batch | Cancel`, ...rowsBefore]);
        let have;
        await until(check, "the open page to show the terminal's request", async () => (have = JSON.stringify(await w.rows())) === want, T, 100).catch((e) => {
            throw new Error(`${e.message}; the page shows ${have}`);
        });
        const seen = Date.now();
        check(w.presses() === pressesBefore, `${w.presses() - pressesBefore} presses were made on the page meanwhile`);
        await w.unreloaded();
        return `on the page ${seen - began} ms after the terminal's command began, ${Math.max(0, seen - said)} ms after it said "The withdrawal is asked for"`;
    });
};

/**
 * A DEPOSIT NAMED IN THE TERMINAL VIEW BY ITS HASH, READ AND PROVEN THERE, AND NOT PUBLISHED (one step). `w`, as for
 * `besideThePage` (`rows()`, `presses()`, `unreloaded()`). `d`: the deposit's `hash` (0x and 64 digits), final on
 * the node by now; `host`, the https front of the development node (her Ethereum node and her beacon node, both);
 * `amount`, as the terminal writes it ("0.03000000").
 */
// (Taller than the other steps' window: the Deposit screen lists the coins, and below them her deposits.)
const TALL = ["--headless", "--size", "120x50"];
/** The deposit's line on the terminal's Deposit screen: the one with the first digits of its hash. */
const depositLine = (screen, hash) => screen.split("\n").find((one) => one.includes(`0x${hash.slice(2, 10)}`));
/** What the screen says the key will send: [whole sentence, steps, transactions], or null. */
const sends = (screen) => /Bring it over sends (\d+) proof steps? in (\d+) transactions? of this network\./.exec(words(screen));
export const depositNamedInTheTerminal = async (t, w, d) => {
    const { a, step, check } = w;
    await step(a, `A DEPOSIT NAMED IN THE TERMINAL VIEW BY ITS HASH. The terminal has no vault and sent nothing: she sent this deposit from the page's Wallet, and to the terminal it is one "sent from any wallet". Its list of outside hosts is its own: the node's https front is allowed for the app with clpsi's own command (clpsi outside allow eth <host>). In clpsi open eth, on Deposit (2): n and e name her Ethereum node and her beacon node; h takes the hash, and the deposit is read and listed with its proof ready and what the key will send. NOTHING IS PUBLISHED by that: the open page's rows are what they were`, async () => {
        await t.run(["vault", "unlock", "--password-stdin"], t.password + "\n");
        // FAULT CAUGHT (by the step failing where this is left out): a terminal that reaches a host its person
        // never allowed.
        const allowed = await t.run(["outside", "allow", "eth", d.host]);
        check(allowed.code === 0, `clpsi outside allow eth ${d.host} ended with ${allowed.code}: ${words(allowed.out + allowed.err).slice(-300)}`);
        const rowsBefore = JSON.stringify(await w.rows());
        const pressesBefore = w.presses();
        const address = `https://${d.host}`;
        const began = Date.now();
        const shown = await t.run([
            "open",
            "eth",
            ...TALL,
            "--keys",
            `until:Signed_in_as 2 until:A_deposit_you_bring_over_yourself n until:Your_Ethereum_node_(https text:${address} Enter until:Your_Ethereum_node_is_set e until:Your_beacon_node_(https text:${address} Enter until:Your_beacon_node_is_set h until:transaction_hash_(0x text:${d.hash} Enter until:proof_ready dump`,
        ]);
        const [ready] = dumps(shown.out);
        check(shown.code === 0 && ready, `clpsi open eth ended with ${shown.code}: ${words(shown.out + shown.err).slice(-900)}`);
        // FAULT CAUGHT: a node named in the terminal that the plugin did not keep (the read would then ask nobody).
        check(words(ready).includes(`Your Ethereum node: ${d.host}`) && words(ready).includes(`Your beacon node: ${d.host}`), `the terminal's Deposit screen says of her nodes: ${JSON.stringify(ready.split("\n").filter((line) => /Your (Ethereum|beacon) node/.test(line)).map(words))}`);
        const line = depositLine(ready, d.hash);
        // FAULT CAUGHT: a deposit named by its hash that is never read, or read and never said to be ready; the
        // amount at another scale than the coin's.
        check(line && /\bproof ready\b/.test(line) && line.includes(`${d.amount} `), `of the deposit the terminal's screen says: ${JSON.stringify(words(line ?? ""))}; its screen: ${words(ready).slice(0, 1200)}`);
        const sentence = sends(ready);
        check(sentence, `the terminal's screen does not say what the key sends: ${words(ready).slice(0, 1200)}`);
        // FAULT CAUGHT: a proof published because it was made (nobody pressed for that).
        await new Promise((done) => setTimeout(done, 3000));
        check(JSON.stringify(await w.rows()) === rowsBefore && w.presses() === pressesBefore, `the page's rows went from ${rowsBefore} to ${JSON.stringify(await w.rows())} with nothing pressed for it`);
        await w.unreloaded();
        return `the terminal's line: "${words(line)}"; the key would send ${sentence[1]} proof steps in ${sentence[2]} transaction(s); the whole command took ${Math.round((Date.now() - began) / 1000)} s`;
    });
};

/**
 * THAT DEPOSIT, BROUGHT OVER IN THE TERMINAL VIEW (one step, later). `w` and `d` as above; and of `d`: `row`, the
 * page's words for it under way ("Move in 0.03 eth | credited"); `held`, what the page then says the bridge holds
 * for her of ETH.
 */
export const broughtOverInTheTerminal = async (t, w, d) => {
    const { a, step, check, name } = w;
    await step(a, `THAT DEPOSIT, BROUGHT OVER IN THE TERMINAL VIEW. clpsi open eth again, on Deposit (2): the terminal's own device kept the deposit (final on Ethereum) and not its proof; r reads again, and its proof is ready; o publishes it, signed by the terminal's key for ${name}, and its line says credited. THE OPEN PAGE, WITH NOTHING PRESSED there and no reload, shows the deposit under way as credited, and ${d.held} eth held for her`, async () => {
        await t.run(["vault", "unlock", "--password-stdin"], t.password + "\n");
        const rowsBefore = await w.rows();
        const pressesBefore = w.presses();
        const began = Date.now();
        const shown = await t.run(["open", "eth", ...TALL, "--keys", `until:Signed_in_as 2 until:A_deposit_you_bring_over_yourself until:final_on_Ethereum dump r until:proof_ready dump o wait:300 gone:Bringing_it_over until:Credited. dump`]);
        const brought = Date.now();
        const [kept, ready, credited] = dumps(shown.out);
        check(shown.code === 0 && kept && ready && credited, `clpsi open eth ended with ${shown.code}: ${words(shown.out + shown.err).slice(-900)}`);
        // FAULT CAUGHT: a list that did not outlive the view (the terminal would have to be told the hash again);
        // a proof kept and published as it was made, for a relay that has moved on since.
        check(depositLine(kept, d.hash) && /\bfinal on Ethereum\b/.test(depositLine(kept, d.hash)) && !sends(kept), `opened again, the terminal's screen says of the deposit: ${JSON.stringify(words(depositLine(kept, d.hash) ?? ""))}; its screen: ${words(kept).slice(0, 1200)}`);
        const sentence = sends(ready);
        check(depositLine(ready, d.hash) && /\bproof ready\b/.test(depositLine(ready, d.hash)) && sentence, `after r the terminal's screen says of the deposit: ${JSON.stringify(words(depositLine(ready, d.hash) ?? ""))}; its screen: ${words(ready).slice(0, 1200)}`);
        const line = depositLine(credited, d.hash);
        check(line && /\bcredited\b/.test(line) && !/proof ready/.test(line), `after o the terminal's screen says of the deposit: ${JSON.stringify(words(line ?? ""))}; its screen: ${words(credited).slice(0, 1200)}`);
        // FAULT CAUGHT: the page showing only what was brought over in it.
        let have;
        await until(check, "the open page to show the deposit as credited", async () => (have = await w.rows()).includes(d.row) && have.length === rowsBefore.length + 1, T, 100).catch((e) => {
            throw new Error(`${e.message}; the page shows ${JSON.stringify(have)}`);
        });
        const seen = Date.now();
        await until(check, `${d.held} held, on the page`, async () => (await w.said("held-amount")) === d.held);
        check(w.presses() === pressesBefore, `${w.presses() - pressesBefore} presses were made on the page meanwhile`);
        await w.unreloaded();
        return `the terminal's line: "${words(line)}"; it sent ${sentence[1]} proof steps in ${sentence[2]} transaction(s); the whole command took ${Math.round((brought - began) / 1000)} s; on the page ${Math.max(0, seen - brought)} ms after it ended`;
    });
};

/**
 * THE TERMINAL VIEW BESIDE THE OPEN PAGE (three steps). `t`: the terminal `signedIn` answered. `w`, as above, and
 * `to` (an Ethereum address, 0x and 40 digits) and the page's own readers: `rows()` ("Under way", a line a row),
 * `said(testid)`, `press(locator)`, `presses()` (how many presses the walk has made), `cancelOf(at)` (the Cancel
 * of the row of "Under way" at that place), `unreloaded()`.
 */
export const besideThePage = async (t, w) => {
    const { a, step, check, name } = w;
    let lockedBefore;
    await step(a, `clpsi open eth draws what the page shows: signed in as ${name}, and what is in the vault and what is locked are the page's own figures; of her own Ethereum wallet it says one line, in the plugin's words: "${NO_VAULT}"`, async () => {
        // (Its vault is unlocked as at the start, whatever time has passed.)
        await t.run(["vault", "unlock", "--password-stdin"], t.password + "\n");
        const shown = await t.view("until:Signed_in_as until:In_the_vault until:A_terminal_has_no_vault dump");
        const screen = dumps(shown.out)[0];
        check(shown.code === 0 && screen, `clpsi open eth ended with ${shown.code}: ${words(shown.out + shown.err).slice(-500)}`);
        check(words(screen).includes(`Signed in as ${name}`), `the terminal's screen: ${words(screen).slice(0, 400)}`);
        // FAULT CAUGHT: the terminal view saying nothing of the wallet (a person would look for their coins there),
        // or the plugin taking a client that has no vault call for a vault that is locked or could not be asked.
        const line = screen.split("\n").filter((row) => row.includes("A terminal has no vault"));
        check(line.length === 1 && words(line[0]).includes(NO_VAULT), `of the wallet the terminal's screen says: ${JSON.stringify(line.map(words))}`);
        const page = { reserve: Number(await w.said("reserve")), locked: Number(await w.said("locked")) };
        const term = { reserve: figure(screen, "In the vault"), locked: figure(screen, "Locked") };
        check(term.reserve === page.reserve && term.locked === page.locked, `the terminal says ${JSON.stringify(term)}; the page says ${JSON.stringify(page)}`);
        lockedBefore = term.locked;
        await w.unreloaded();
        return `in the vault ${term.reserve}, locked ${term.locked}, on both`;
    });

    const AMOUNT = "0.0002";
    const ROW = `Move out ${AMOUNT} eth`;
    const lockedWith = Math.round((lockedBefore + Number(AMOUNT) + 0.00001) * 1e8) / 1e8;
    await step(a, `A MOVE OUT ASKED IN THE TERMINAL VIEW (3, w, the address, ${AMOUNT}, Enter) shows in the open page WITH NOTHING PRESSED there and no reload: her row, waiting for a batch with Cancel, and ${lockedWith} locked`, async () => {
        const rowsBefore = await w.rows();
        const pressesBefore = w.presses();
        const began = Date.now();
        const asked = await t.view(`until:Signed_in_as 3 until:Withdraw_eth: w until:To_(0x text:${w.to} Enter until:Amount_of_eth text:${AMOUNT} Enter until:The_withdrawal_is_asked_for dump`);
        const said = Date.now();
        check(asked.code === 0, `the terminal's withdrawal ended with ${asked.code}: ${words(asked.out + asked.err).slice(-500)}`);
        // FAULT CAUGHT: the page shows only what was asked for in it (its own optimistic row), and not what the
        // chain says of the account: a request made anywhere else never appears until the page is loaded anew.
        const want = JSON.stringify([`${ROW} | waiting for a batch | Cancel`, ...rowsBefore]);
        let have;
        await until(check, "the open page to show the terminal's request", async () => (have = JSON.stringify(await w.rows())) === want, T, 100).catch((e) => {
            throw new Error(`${e.message}; the page shows ${have}`);
        });
        const seen = Date.now();
        await until(check, `${lockedWith} locked, on the page`, async () => Number(await w.said("locked")) === lockedWith);
        check(w.presses() === pressesBefore, `${w.presses() - pressesBefore} presses were made on the page meanwhile`);
        await w.unreloaded();
        return `on the page ${seen - began} ms after the terminal's command began, ${Math.max(0, seen - said)} ms after it said "The withdrawal is asked for"`;
    });

    await step(a, `ITS CANCEL PRESSED ON THE PAGE shows in the open terminal view WITH NO KEY SENT to it: what is locked goes from ${lockedWith} back to ${lockedBefore} on its first screen`, async () => {
        const waits = Array.from({ length: 150 }, () => "wait:1000 dump").join(" ");
        const watching = t.start(["open", "eth", ...SCREEN, "--keys", `until:Signed_in_as until:In_the_vault dump ${waits}`]);
        try {
            const first = await until(check, "the terminal view, open", async () => {
                check(watching.code === undefined, `the terminal view ended (exit ${watching.code}): ${words(watching.out + watching.err).slice(-400)}`);
                return dumps(watching.out)[0];
            });
            check(figure(first, "Locked") === lockedWith, `the open terminal view says ${figure(first, "Locked")} is locked, not ${lockedWith}: ${words(first).slice(0, 300)}`);
            check((await w.rows())[0] === `${ROW} | waiting for a batch | Cancel`, `the page's first row is ${(await w.rows())[0]}`);
            const pressed = Date.now();
            await w.press(w.cancelOf(0));
            // FAULT CAUGHT: the terminal view reads once and stands still, or follows only what was done in it.
            await until(check, "the open terminal view to show the page's cancel", async () => figure(dumps(watching.out).at(-1), "Locked") === lockedBefore, T, 100);
            const seen = Date.now();
            await until(check, "the page's row, cancelled", async () => (await w.rows())[0] === `${ROW} | cancelled`);
            await w.unreloaded();
            return `in a dump of the terminal ${seen - pressed} ms after the press (it is dumped once a second); ${dumps(watching.out).length} dumps, no key sent`;
        } finally {
            watching.child.kill();
        }
    });
};
