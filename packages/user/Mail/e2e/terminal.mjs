// terminal.mjs: ChainMail's TERMINAL VIEW, live in clpsi, on a scratch chain.
//
//   CLPSI=<clpsi built from this tree> CLPSI_VAULT_WASM=<vault.wasm> node terminal.mjs
//
// Two new accounts. In a (headless) browser alice writes to bob, who has never opened ChainMail anywhere. Then:
//   1. bob signs a TERMINAL in through the browser (clpsi's own sign-in screen; the Vault's cli-login page in a
//      browser where bob is signed in, his passkey asked anew): the terminal is handed his signing key and his key
//      roots, so the terminal's vault answers ChainMail's plugin as the browser's does;
//   2. `clpsi call mail open`: the mail opens in the terminal (the same plugin as the page, the terminal's store);
//   3. `clpsi open mail`: the list shows her message, unread; Enter reads it (what she wrote, opened with his key);
//   4. `r` answers it, typed in the view, Ctrl+S sends (the transaction approved by --yes);
//   5. her browser shows his answer in the thread; his terminal shows it under Sent and the thread as 2 messages;
//   6. search, a star and the folders, pressed in the view.
// PASS/FAIL lines, the screens as text; exit 1 on a FAIL. The terminal's home is a new directory of the run under
// CLPSI_HOMES, left in place.
import { execFile, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const LIB = process.env.MAIL_E2E_LIB ?? "/Users/dlarimer/agents/app/forum-build/mail/notes/e2e/chat-lib.mjs";
const { HOST, PORT, known, launch, newDevice, signUp, openApp, dockAccount, testName, until, sleep } = await import(LIB);

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const step = async (what, fn) => {
    try {
        return say(true, what, (await fn()) ?? "");
    } catch (e) {
        return say(false, what, e.message.split("\n")[0].slice(0, 700));
    }
};
const CLPSI = process.env.CLPSI;
if (!CLPSI || !process.env.CLPSI_VAULT_WASM) {
    console.log("usage: CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> node terminal.mjs");
    process.exit(2);
}
const show = (screen) => console.log(screen.split("\n").filter((l) => l.trim()).map((l) => `      | ${l.trimEnd()}`).join("\n"));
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

const [alice, bob] = [testName("termal"), testName("termbo")];
console.log(`accounts: ${alice}, ${bob}   chain: http://${HOST}:${PORT}`);
const SUBJECT = "Boat on Sunday";
const BODY = "Tide is at nine. Bring the **red** sail.";
const ANSWER = "Nine it is, from a terminal.";

const browser = await launch();
const A = sheets(await newDevice(browser, { label: "A (alice)" }));
const D = await newDevice(browser, { label: "D (bob, the browser that signs the terminal in)" });
const t0 = Date.now();
// The terminal's home: a new directory of this run under CLPSI_HOMES. NOTHING IS DELETED here: a run leaves its
// directory (a scratch account's key files, under the walk's passphrase) for whoever ran it to look at and remove.
const HOMES = process.env.CLPSI_HOMES ?? "/Users/dlarimer/agents/app/forum-build/mail/clpsi-home";
const home = path.join(HOMES, `run-${new Date().toISOString().replace(/[^0-9]/g, "").slice(0, 14)}`);
fs.mkdirSync(home, { recursive: true });
const env = { ...process.env, CLPSI_HOME: home, CLPSI_PASSPHRASE: "walk", CLPSI_PASSPHRASE_STORE: "file", CLPSI_NO_BROWSER: "1" };
const node = ["-a", `http://${HOST}:${PORT}`];
/** One clpsi command: { code, out, err }. */
const clpsi = (args, over = {}) => new Promise((done) => execFile(CLPSI, [...node, ...args], { env: { ...env, ...over }, timeout: 120000, maxBuffer: 8 << 20 }, (error, out, err) => done({ code: error ? (error.code ?? 1) : 0, out, err })));
const call = async (method, args = {}, more = []) => {
    const r = await clpsi(["call", "mail", method, JSON.stringify(args), ...more]);
    if (r.code !== 0) throw new Error(`clpsi call mail ${method}: ${(r.err || r.out).trim().split("\n").slice(-2).join(" ").slice(0, 500)}`);
    return JSON.parse(r.out.trim().split("\n").filter((l) => !/^(applied in|as of) block/.test(l)).join("\n"));
};
/** The view, with keys: the screens it dumped (the last is the screen at the end). */
const view = async (keys, more = []) => {
    const r = await clpsi(["open", "mail", "--headless", "--size", "110x28", ...more, "--keys", keys]);
    const screens = r.out.split("----\n");
    if (r.code !== 0) {
        show(screens[screens.length - 1]);
        throw new Error((r.err || "").trim().split("\n").slice(-2).join(" | ").slice(0, 500) || `clpsi open mail ended with ${r.code}`);
    }
    return screens;
};
const under = (text) => text.replace(/ /g, "_");

try {
    await step(`${alice} and ${bob} sign up in browsers; ${alice} writes to ${bob}, who has never opened ChainMail anywhere`, async () => {
        await signUp(A, alice);
        await signUp(D, bob);
        const fa = await openApp(A, "mail", { ready: async (f) => (await f.locator(".mail").count()) > 0 });
        await until("his keys", async () => {
            await fa.locator(".side .write").click();
            const field = fa.locator('.people[data-people="To"] input');
            await field.fill(bob);
            const option = fa.locator(".suggest li", { hasText: bob });
            const ok = await until("a suggestion", () => option.isVisible(), 8000).then(async () => !/not set up/.test(await option.innerText()), () => false);
            if (!ok) await fa.locator('.compose .tools button[aria-label^="Discard"]').click();
            return ok || undefined;
        }, 120000, 1500);
        await fa.locator('.people[data-people="To"] input').press("Enter");
        await fa.locator('input[data-field="line"]').fill(SUBJECT);
        await fa.locator('textarea[data-field="body"]').fill(BODY);
        await fa.locator(".compose .primary", { hasText: "Send" }).click();
        await until("Sent", async () => /^Sent$/.test((await fa.locator(".toast").innerText().catch(() => "")).trim()) || undefined, 90000);
        A.frame = fa;
        return `"${SUBJECT}" sent by the mailbox`;
    });

    await step(`${bob} signs a TERMINAL in through the browser: clpsi's own sign-in screen, the Vault's page in the browser, the passkey asked anew`, async () => {
        const linkFile = path.join(home, "link.txt");
        const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x30", "--keys", "until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:If_it_asks_for_a_code dump wait:15000 dump wait:15000 dump wait:15000 dump wait:90000"], {
            env: { ...env, CLPSI_SIGNIN_LINK_FILE: linkFile },
            stdio: ["ignore", "pipe", "pipe"],
        });
        let screens = "";
        child.stdout.on("data", (d) => (screens += d));
        child.stderr.on("data", (d) => (screens += d));
        try {
            const link = await until("the terminal's link", () => (fs.existsSync(linkFile) && fs.readFileSync(linkFile, "utf8").split("\n").length >= 2 ? fs.readFileSync(linkFile, "utf8").split("\n")[0] : undefined), 60000).catch((e) => {
                show(screens.split("----").slice(-2).join("\n"));
                throw e;
            });
            // (The scratch chain is plain http; the terminal writes the link for a network's https.)
            const page = D.page;
            await page.goto("about:blank");
            await page.goto(link.replace(/^https:/, "http:"));
            await page.waitForURL((u) => u.host === `vault.${HOST}:${PORT}` && u.pathname === "/cli-login.html", { timeout: 30000 });
            await page.waitForSelector("#cl-name:not([hidden])", { timeout: 30000 });
            await page.fill("#cl-name", bob);
            const what = ((await page.textContent("#cl-what")) ?? "").replace(/\s+/g, " ");
            let tab;
            D.context.once("page", (opened) => (tab = opened));
            await page.click("#cl-approve");
            let typed = false, pressed = false, refusal = "";
            await until("the page to tell the terminal", async () => {
                if (tab) return true;
                const shown = (id) => page.locator(`#${id}:not([hidden])`).isVisible().catch(() => false);
                if (await shown("notice")) return (refusal = (await page.locator("#notice").innerText()).slice(0, 300));
                if (!typed && (await shown("view-password")) && known(bob)?.password) {
                    await page.fill("#pw-input", known(bob).password);
                    await page.locator("#pw-form button[type=submit]").click();
                    typed = true;
                } else if (!pressed && (await shown("view-send")) && (await shown("cl-send"))) {
                    await page.click("#cl-send");
                    pressed = true;
                }
                return undefined;
            }, 120000);
            if (!tab) throw new Error(`the page says: ${refusal}`);
            await tab.waitForLoadState("domcontentloaded");
            const said = (await tab.locator("body").innerText()).replace(/\s+/g, " ");
            if (!said.includes(`signed in as ${bob}`)) throw new Error(`the terminal's tab says: ${said.slice(0, 200)}`);
            await tab.close();
            const who = await until("the terminal to be signed in", async () => ((await clpsi(["whoami"])).out.includes(bob) ? "yes" : undefined), 40000).catch((e) => {
                show(screens.split("----").slice(-2).join("\n"));
                throw e;
            });
            const files = fs.readdirSync(path.join(home, "keys")).sort().join(", ");
            return `the page said what is handed over ("…${what.slice(-74)}"); whoami: ${who}; the terminal's vault keeps: ${files}`;
        } finally {
            child.kill();
        }
    });

    await step(`clpsi's list of apps (its names come from rust/psibase_client_plugin/apps.txt, which has no line for mail yet: the view opens by the app's account name all the same)`, async () => {
        const r = await clpsi(["apps"]);
        const line = r.out.split("\n").find((l) => /^mail\b/i.test(l.trim()));
        return line ? `listed: ${line.trim().replace(/\s+/g, " ")}` : `not listed among ${r.out.trim().split("\n").length - 1} apps`;
    });

    await step(`clpsi call mail open: the mail opens in the terminal (his key roots, answered by the terminal's vault), and the mailbox has her message`, async () => {
        const status = await call("open");
        if (!status.open || status.user !== bob) throw new Error(JSON.stringify(status));
        const came = await call("sync");
        const again = await call("status");
        return `open: ${status.open}, keys: ${status.keys}; sync took ${came}; unread ${again.unread}`;
    });

    await step(`clpsi open mail: the LIST shows her message, unread; Enter READS it: what she wrote, opened with his key, the Markdown as plain words`, async () => {
        const screens = await view(`until:${under(SUBJECT)} dump Enter until:Tide_is_at_nine dump`);
        show(screens[0]);
        console.log("      ----");
        show(screens[1]);
        if (!screens[0].includes(alice.slice(0, 8)) || !screens[0].includes("1 unread")) throw new Error("the list does not say who or that it is unread");
        if (!screens[1].includes("Bring the red sail.") || screens[1].includes("**")) throw new Error("the message is not drawn as plain words");
        return "the two screens above";
    });

    await step(`in the view: r answers, the words are typed, Ctrl+S sends (the transaction approved by --yes), and the thread has 2 messages`, async () => {
        const screens = await view(`until:${under(SUBJECT)} Enter until:Tide_is_at_nine r until:Ctrl+S_send dump text:${under(ANSWER)} dump Ctrl-S gone:Ctrl+S_send wait:1500 dump`, ["--yes"]);
        show(screens[1]);
        console.log("      ----");
        show(screens[2]);
        if (!screens[1].includes(ANSWER)) throw new Error("what was typed is not on the screen");
        if (!/\(2\)/.test(screens[2]) || !/\bSent\b/.test(screens[2])) throw new Error("the list does not show the thread as 2 messages, or the view did not say Sent");
        return "the view said Sent; the thread is 2 messages in his list";
    });

    await step(`${alice}'s BROWSER shows his answer in the thread`, async () => {
        const fa = A.frame;
        await fa.locator('.side [data-folder="inbox"]').click();
        const row = fa.locator(".line", { hasText: SUBJECT });
        await until("his answer in her inbox", async () => {
            await fa.locator('.list [aria-label="Look for new mail"], .list [title="Look for new mail"]').first().click({ timeout: 1500 }).catch(() => {});
            return (await row.isVisible()) || undefined;
        }, 90000, 2000);
        await row.locator(".open").click();
        const text = await until("his words", async () => {
            const all = (await fa.locator(".thread").innerText()).replace(/\s+/g, " ");
            return all.includes(ANSWER) ? all : undefined;
        }, 30000);
        return `the thread in her page has "${ANSWER}" (dock says ${await dockAccount(A)}); ${text.length} characters shown`;
    });

    await step(`in the view: a star, a search with an operator, and the folders`, async () => {
        const screens = await view(`until:${under(SUBJECT)} s wait:800 dump / text:from:${alice}_tide Enter until:Results_for dump g until:Folders dump`);
        show(screens[1]);
        console.log("      ----");
        show(screens[2]);
        if (!screens[0].includes("★")) throw new Error("no star on the line");
        if (!screens[1].includes(SUBJECT)) throw new Error("the search did not find it");
        if (!/Sent/.test(screens[2]) || !/Spam/.test(screens[2])) throw new Error("the folders are not listed");
        return "the screens above";
    });
} finally {
    await clpsi(["broker", "stop"]).catch(() => {});
    await clpsi(["vault", "stop"]).catch(() => {});
    for (const d of [A, D]) d.closed = true;
    if (failed) for (const d of [A, D]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /pageerror|http 4|http 5|error/i.test(l)).slice(-15).join("\n")}`);
    await browser.close();
}
console.log(`(${((Date.now() - t0) / 1000).toFixed(0)} s)   the terminal's home, left in place: ${home}`);
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
