// terminal.mjs: Chat's TERMINAL VIEW (cli-view), live in clpsi, signed in, on the scratch chain.
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/terminal.mjs
//   (CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> to name other builds; DIST=<dir with client/ and cli/>)
//
// Three NEW accounts each run: A, B, C. Browsers are headless Chromium, through the Home dock (chat-lib.mjs).
//   1. In browsers A writes to B, B accepts and answers (history, made with both pages open).
//      Then A's page leaves Chat, and B writes again: that one goes by the chain's mailbox.
//   2. A TERMINAL signs in as A through the browser (clpsi's own sign-in; the Vault's page hands over A's key and
//      key roots), and `clpsi open chat` shows the list and the conversation: the screens at 80x24.
//   3. A line is typed in the terminal and sent; B's browser shows it. What clpsi asks before a transaction.
//   4. B writes while the terminal sits in the conversation: whether the line comes by itself, and after how long.
//   5. A new message from the terminal: a bad name, a name no account has, then C; a line is sent to C.
//   6. A terminal that was not given the roots (a copy of the terminal's home without them): the gate's words.
//   7. 40 columns: the list and a conversation.
// The view's modules are loaded from DIST (`--dev chat=…`), not from the chain: what is run is what was built here.
// PASS / FAIL / NOTE lines, the screens as text; exit 1 on a FAIL. The terminal's home is a new directory of the
// run under CLPSI_HOMES, left in place (nothing is deleted here). Never the person's own ~/.clpsi or Keychain.
import { execFile, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { HOST, PORT, known, launch, newDevice, signUp, openApp, appFrame, testName, until, sleep } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

const HERE = path.dirname(new URL(import.meta.url).pathname);
// (clpsi must answer `host::app_secret`, rust/clpsi of ca8b708a7d or later: one from before shows "This terminal
// client and Chat do not fit each other". The pair below is a borrowed build that does.)
const CLPSI = process.env.CLPSI ?? "/Users/dlarimer/agents/app/forum-build/mail/clpsi-bin/clpsi";
const VAULT = process.env.CLPSI_VAULT_WASM ?? "/Users/dlarimer/agents/app/forum-build/mail/clpsi-bin/vault.wasm";
const DIST = process.env.DIST ?? path.resolve(HERE, "../client-plugin/dist");
const HOMES = process.env.CLPSI_HOMES ?? "/Users/dlarimer/agents/app/forum-build/chat/clpsi-home";

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`NOTE ${text}`);
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        return say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 700));
    }
};
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const flat = (text) => text.replace(/\s+/g, " ").trim();
const show = (screen, width = 80) => console.log([`      +${"-".repeat(width)}+`, ...screen.replace(/\n+$/, "").split("\n").map((l) => `      |${l.trimEnd().padEnd(width)}|`), `      +${"-".repeat(width)}+`].join("\n"));

// ------------------------------------------------------------------ the browsers
const F = (d) => appFrame(d, "chat");
/** Every sheet another app puts up over Chat is answered as a person who agrees answers it. */
const sheets = (d) => {
    void (async () => {
        while (!d.closed) {
            await sleep(250);
            const sheet = d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
            await sheet?.locator("button", { hasText: /^Allow/ }).first().click({ timeout: 2000 }).catch(() => {});
        }
    })();
    return d;
};
const openChat = async (d) => {
    await openApp(d, "chat");
    await until(`${d.account}'s Chat to show its list`, async () => ((await F(d)?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000, 250);
};
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const sendText = async (d, text) => {
    const box = F(d).locator('[data-testid="composer-text"]');
    await box.click();
    await box.pressSequentially(text, { delay: 5 });
    await box.press("Enter");
    await until(`"${text}" to be sent`, async () => ["sent", "delivered", "read"].includes(await msg(d, text).first().getAttribute("data-state").catch(() => null)) || undefined, 60000, 200);
    return Date.now();
};

// ------------------------------------------------------------------ the terminal
const home = path.join(HOMES, `run-${new Date().toISOString().replace(/[^0-9]/g, "").slice(0, 14)}`);
fs.mkdirSync(home, { recursive: true });
const env = { ...process.env, CLPSI_HOME: home, CLPSI_PASSPHRASE: "walk-only", CLPSI_PASSPHRASE_STORE: "file", CLPSI_NO_BROWSER: "1", CLPSI_VAULT_WASM: VAULT };
const node = ["-a", `http://${HOST}:${PORT}`, "--dev", `chat=${DIST}`];
/** One clpsi command: { code, out, err }. */
const clpsi = (args, over = {}) => new Promise((done) => execFile(CLPSI, [...node, ...args], { env: { ...env, ...over }, timeout: 180000, maxBuffer: 8 << 20 }, (error, out, err) => done({ code: error ? (error.code ?? 1) : 0, out, err })));
const under = (text) => text.replace(/ /g, "_");
/** The view, with keys: the screens it dumped (the last is the screen at the end). `ok: false`: it may end badly, the screens are wanted all the same. */
const view = async (keys, { size = "80x24", more = [], over = {}, must = true } = {}) => {
    const r = await clpsi(["open", "chat", "--headless", "--size", size, ...more, "--keys", keys], over);
    const screens = r.out.split("----\n");
    if (r.code !== 0 && must) {
        show(screens[screens.length - 1], Number(size.split("x")[0]));
        throw new Error((r.err || "").trim().split("\n").slice(-2).join(" | ").slice(0, 500) || `clpsi open chat ended with ${r.code}`);
    }
    return Object.assign(screens, { code: r.code, err: r.err });
};
/** The rows of the view inside clpsi's frame: the screen's lines, as they are. */
const rows = (screen) => screen.split("\n").map((l) => l.trimEnd());
const has = (screen, text) => flat(screen).includes(text);

const [alice, bob, carol] = [testName("terma"), testName("termb"), testName("termc")];
console.log(`accounts: ${alice}, ${bob}, ${carol}   chain: http://${HOST}:${PORT}\nclpsi: ${CLPSI}\nvault: ${VAULT}\nmodules: ${DIST} (cli.wasm ${fs.statSync(path.join(DIST, "cli/cli.wasm")).size} bytes)\nthe terminal's home: ${home}`);
const FIRST = "hello from the browser";
const ANSWER = "hi, answered in the browser";
const MAILED = "this one waits in the mailbox";
const TYPED = "written in a terminal";
const LIVE = "said while the terminal watches";
const TO_C = "a first line from a terminal";

let asked = "";
const browser = await launch();
const A = sheets(await newDevice(browser, { label: "A" }));
const B = sheets(await newDevice(browser, { label: "B" }));
const C = sheets(await newDevice(browser, { label: "C" }));
const t0 = Date.now();

try {
    await step(`1. ${alice}, ${bob} and ${carol} sign up and open Chat in browsers; ${alice} writes to ${bob}, who accepts and answers`, async () => {
        await signUp(A, alice);
        await signUp(B, bob);
        await signUp(C, carol);
        for (const d of [A, B, C]) await openChat(d);
        await F(A).locator('[data-testid="nav-new"]').click();
        await F(A).locator('[data-testid="people-filter"]').fill(bob);
        const person = F(A).locator(`[data-testid="person"][data-person="${bob}"]`);
        await until(`${bob} in the picker`, () => person.isVisible(), 60000);
        await person.click();
        await until("the conversation", () => F(A).locator('[data-testid="composer-text"]').isVisible(), 30000);
        await sendText(A, FIRST);
        const request = F(B).locator('[data-testid="request-row"]');
        await until("the request", () => request.first().isVisible(), 60000);
        await request.locator("button", { hasText: /^Accept$/ }).click();
        await until("the message at B", () => msg(B, FIRST).isVisible(), 30000);
        await sendText(B, ANSWER);
        await until("the answer at A", () => msg(A, ANSWER).isVisible(), 60000);
        return `"${FIRST}" / "${ANSWER}"`;
    });

    await step(`1. ${alice}'s page leaves Chat; ${bob} writes "${MAILED}": nobody of ${alice} is there, it goes by the mailbox`, async () => {
        await A.page.goto("about:blank");
        await sleep(3000);
        await sendText(B, MAILED);
        return `${bob}'s bubble says ${await msg(B, MAILED).first().getAttribute("data-state")}`;
    });

    await step(`2. ${alice} signs a TERMINAL in through the browser: clpsi's own sign-in screen, the Vault's page, the passkey asked anew`, async () => {
        const linkFile = path.join(home, "link.txt");
        const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x30", "--keys", "until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:If_it_asks_for_a_code dump wait:15000 dump wait:15000 dump wait:15000 dump wait:90000"], { env: { ...env, CLPSI_SIGNIN_LINK_FILE: linkFile }, stdio: ["ignore", "pipe", "pipe"] });
        let screens = "";
        child.stdout.on("data", (d) => (screens += d));
        child.stderr.on("data", (d) => (screens += d));
        const last = () => show(screens.split("----").slice(-2).join("\n"), 120);
        try {
            const link = await until("the terminal's link", () => (fs.existsSync(linkFile) && fs.readFileSync(linkFile, "utf8").split("\n").length >= 2 ? fs.readFileSync(linkFile, "utf8").split("\n")[0] : undefined), 60000).catch((e) => (last(), Promise.reject(e)));
            // (The scratch chain is plain http; the terminal writes the link for a network's https.)
            const page = A.page;
            await page.goto(link.replace(/^https:/, "http:"));
            await page.waitForURL((u) => u.host === `vault.${HOST}:${PORT}` && u.pathname === "/cli-login.html", { timeout: 30000 });
            await page.waitForSelector("#cl-name:not([hidden])", { timeout: 30000 });
            await page.fill("#cl-name", alice);
            const what = flat((await page.textContent("#cl-what")) ?? "");
            let tab;
            A.context.once("page", (opened) => (tab = opened));
            await page.click("#cl-approve");
            let typed = false, pressed = false, refusal = "";
            await until("the page to tell the terminal", async () => {
                if (tab) return true;
                const shown = (id) => page.locator(`#${id}:not([hidden])`).isVisible().catch(() => false);
                if (await shown("notice")) return (refusal = (await page.locator("#notice").innerText()).slice(0, 300));
                if (!typed && (await shown("view-password")) && known(alice)?.password) {
                    await page.fill("#pw-input", known(alice).password);
                    await page.locator("#pw-form button[type=submit]").click();
                    typed = true;
                } else if (!pressed && (await shown("view-send")) && (await shown("cl-send"))) {
                    await page.click("#cl-send");
                    pressed = true;
                }
                return undefined;
            }, 120000);
            hold(tab, `the page says: ${refusal}`);
            await tab.waitForLoadState("domcontentloaded");
            const said = flat(await tab.locator("body").innerText());
            hold(said.includes(`signed in as ${alice}`), `the terminal's tab says: ${said.slice(0, 200)}`);
            await tab.close();
            await page.goto("about:blank");
            const who = await until("the terminal to be signed in", async () => ((await clpsi(["whoami"])).out.includes(alice) ? "yes" : undefined), 40000).catch((e) => (last(), Promise.reject(e)));
            return `the page said what is handed over ("…${what.slice(-74)}"); whoami: ${who}; the terminal's vault keeps: ${fs.readdirSync(path.join(home, "keys")).sort().join(", ")}`;
        } finally {
            child.kill();
        }
    });

    // What is asked before a transaction: the first open WITHOUT --yes, looked at as it is.
    await step(`2. clpsi open chat, WITHOUT --yes: what the first open shows (the mail that waits is acknowledged in a transaction)`, async () => {
        const screens = await view(`wait:6000 dump`, { must: false });
        show(screens[0]);
        asked = flat(screens[0]);
        return `clpsi ended with ${screens.code}`;
    });

    let listScreen = "", threadScreen = "";
    await step(`2. clpsi open chat --yes, 80x24: the LIST has ${bob} with "${MAILED}" as its last line, marked; Enter reads it`, async () => {
        const screens = await view(`until:@${bob} wait:2500 dump Enter until:Esc_back wait:2500 dump`, { more: ["--yes"] });
        listScreen = screens[0];
        show(listScreen);
        show(screens[1]);
        const line = rows(listScreen).find((l) => l.includes(`@${bob}`)) ?? "";
        hold(line.includes(MAILED.slice(0, 20)), `the line of ${bob} says: ${line}`);
        hold(/(\(\d+\)|request)\s*│?\s*$/.test(line), `no unread or request mark on: ${line}`);
        hold(has(screens[1], MAILED) && has(screens[1], `@${bob}`), "the conversation does not show what came by the mailbox");
        // THIS DEVICE'S STORE IS ITS OWN: what the account accepted and said in a browser reaches another device of
        // it over a direct channel between them, which a terminal has not. So here the conversation is a REQUEST
        // again, with only what the mailbox brought.
        if (has(screens[1], "is not in your contacts")) note(`in the terminal the conversation is a REQUEST again (it was accepted in ${alice}'s browser): the terminal has only what the mailbox brought it`);
        return `the list's line: "${flat(line)}"`;
    });
    await step(`2. a accepts it in the terminal; the conversation at 80x24; what of the browsers' history this device has`, async () => {
        const screens = await view(`until:@${bob} Enter until:Esc_back a until:Enter_send wait:3000 dump`, { more: ["--yes"] });
        threadScreen = screens[0];
        show(threadScreen);
        hold(has(threadScreen, MAILED) && has(threadScreen, "> _"), "the accepted conversation, with its input");
        const [first, answer] = [has(threadScreen, FIRST), has(threadScreen, ANSWER)];
        if (!first || !answer) note(`of what was said in the browsers the terminal shows: "${FIRST}": ${first}; "${ANSWER}": ${answer}. Own devices are made equal over a direct channel only; a terminal has none`);
        return `earlier messages here: ${[first && FIRST, answer && ANSWER].filter(Boolean).join(" / ") || "none"}`;
    });

    await step(`3. in the terminal: a line is typed, Enter sends it (--yes approves the transaction); the thread says so, and ${bob}'s browser shows it`, async () => {
        const screens = await view(`until:@${bob} Enter until:Enter_send text:${under(TYPED)} dump Enter until:You wait:4000 dump`, { more: ["--yes"] });
        show(screens[1]);
        hold(has(screens[0], `> ${TYPED}_`), "what was typed is not in the input");
        hold(has(screens[1], TYPED), "the line is not in the thread");
        const state = (rows(screens[1]).find((l) => /You {2}\d\d:\d\d ·/.test(l)) ?? "").replace(/^.*· /, "").replace(/\s*│?$/, "");
        hold(["Sending", "Sent", "Delivered", "Read"].includes(state), `the state of the line reads: "${state}"`);
        await until(`"${TYPED}" in ${bob}'s browser`, () => msg(B, TYPED).isVisible(), 60000);
        return `the terminal's line says: ${state}; ${bob}'s page shows it`;
    });
    await step(`3. the same WITHOUT --yes: what clpsi asks when a line is sent`, async () => {
        const screens = await view(`until:@${bob} Enter until:Enter_send wait:3000 dump text:asked_first Enter wait:4000 dump`, { must: false });
        show(screens[0]);
        show(screens[1]);
        return `clpsi ended with ${screens.code}`;
    });

    await step(`4. ${bob} writes while the terminal sits in the conversation: the line appears with no key pressed`, async () => {
        const started = Date.now();
        const watching = view(`until:@${bob} Enter until:Enter_send wait:5000 until:${under(LIVE)} dump`, { more: ["--yes"], must: false });
        await sleep(9000);
        const sent = Date.now();
        await sendText(B, LIVE);
        const screens = await watching;
        const took = Date.now() - sent;
        show(screens[0]);
        hold(screens.code === 0 && has(screens[0], LIVE), `it did not appear within 30 s of the view waiting for it (${(screens.err || "").trim().split("\n").slice(-1)[0]?.slice(0, 200)})`);
        return `on the terminal's screen at most ${(took / 1000).toFixed(1)} s after ${bob} pressed Enter (the view was opened ${((sent - started) / 1000).toFixed(0)} s before); nothing was pressed`;
    });

    await step(`5. a new message from the terminal: a bad name and a name no account has are refused with the sentence; ${carol} opens, and a line is sent`, async () => {
        const back = (n) => Array(n).fill("Backspace").join(" ");
        // PROFILES MAY ASK FIRST: the plugin's `people` reads profiles, and where the account has not said whether Chat
        // may, clpsi brings Profiles' own question over the view (seen on the first n of an account). It is shown
        // and LEFT UNDECIDED here (the view is left): New message works all the same, with plain account names.
        const first = await view(`until:@${bob} n wait:5000 dump`, { more: ["--yes"], must: false });
        if (has(first[0], "asks to read profiles")) {
            show(first[0]);
            note(`the first n brought Profiles' question over Chat ("chat asks to read profiles"); left undecided, and New message works without it`);
        }
        const screens = await view(`until:@${bob} n until:New_message text:Bad_Name until:cannot_be_an_account_name dump Enter wait:500 ${back(8)} text:zzqqxx7 until:No_such_account dump ${back(7)} text:${carol} until:>_@${carol} dump Enter until:Enter_send text:${under(TO_C)} Enter until:You wait:4000 dump`, { more: ["--yes"] });
        show(screens[0]);
        show(screens[1]);
        show(screens[3]);
        hold(has(screens[0], `"Bad Name" cannot be an account name, and nobody you talk to matches it.`), "the sentence for a bad name");
        hold(has(screens[1], "No such account: nobody on this network has the account name “zzqqxx7”."), "the sentence for a name no account has");
        hold(has(screens[3], `@${carol}`) && has(screens[3], TO_C) && has(screens[3], "· Sent"), "the conversation with C");
        const row = F(C).locator('[data-testid="request-row"]');
        await until(`the request in ${carol}'s browser`, async () => ((await row.first().isVisible()) && flat(await row.first().innerText()).includes(TO_C)) || undefined, 60000);
        return `${carol}'s page shows a request from ${alice} with the line`;
    });

    await step(`6. a terminal that was NOT given the roots (a copy of this home without them): the gate's words`, async () => {
        const keys = fs.readdirSync(path.join(home, "keys"));
        const roots = keys.filter((f) => /root/i.test(f));
        hold(roots.length > 0, `no file of the roots is told apart among: ${keys.join(", ")} (not walked)`);
        await clpsi(["broker", "stop"]);
        await clpsi(["vault", "stop"]);
        const bare = `${home}-no-roots`;
        fs.mkdirSync(path.join(bare, "keys"), { recursive: true });
        for (const f of fs.readdirSync(home, { withFileTypes: true })) if (f.isFile() && f.name !== "link.txt") fs.copyFileSync(path.join(home, f.name), path.join(bare, f.name));
        for (const f of keys) if (!roots.includes(f)) fs.copyFileSync(path.join(home, "keys", f), path.join(bare, "keys", f));
        const over = { CLPSI_HOME: bare };
        try {
            const screens = await view(`wait:8000 dump`, { over, more: ["--private"], must: false });
            show(screens[0]);
            if (!screens[0].trim()) note(`clpsi ended with ${screens.code}: ${(screens.err || "").trim().split("\n").slice(-3).join(" | ").slice(0, 500)}`);
            hold(has(screens[0], "Unlock your vault to read your messages") && has(screens[0], "sign in again through the browser"), "the gate does not say it");
            hold(!/vault-locked|locked:/.test(screens[0]), "the failure is shown as it travelled");
            return `left out: ${roots.join(", ")}; that home, left in place: ${bare}`;
        } finally {
            await clpsi(["broker", "stop"], over);
            await clpsi(["vault", "stop"], over);
        }
    });

    await step(`7. 40 columns: the list and a conversation`, async () => {
        const screens = await view(`until:@${bob} wait:2000 dump Down Enter until:>_ wait:2500 dump`, { size: "40x20", more: ["--yes"] });
        show(screens[0], 40);
        show(screens[1], 40);
        const wide = [...rows(screens[0]), ...rows(screens[1])].filter((l) => [...l].length > 40);
        hold(wide.length === 0, `wider than 40: ${wide[0]}`);
        hold(has(screens[1], LIVE), "the conversation's last line");
        return "the two screens above";
    });
} finally {
    await clpsi(["broker", "stop"]).catch(() => {});
    await clpsi(["vault", "stop"]).catch(() => {});
    for (const d of [A, B, C]) d.closed = true;
    if (failed) for (const d of [A, B, C]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /pageerror|http 4|http 5|error/i.test(l)).slice(-10).join("\n")}`);
    await browser.close();
}
if (asked) note(`the first open without --yes showed: ${asked.slice(0, 600)}`);
console.log(`(${((Date.now() - t0) / 1000).toFixed(0)} s)   the terminal's home, left in place: ${home}`);
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
