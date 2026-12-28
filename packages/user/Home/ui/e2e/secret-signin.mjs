// A PERSON WHO HAS NO PASSKEY DEVICE AT ALL signs up and signs in with the account's SECRET KEY, typed on the
// vault's page behind "Other options" (Vault ui/src/passkey/secret-key.ts), end to end against a running node, in Chromium
// or (WALK_BROWSER=webkit) in Playwright's WebKit, which is not Safari. The browser is given NO virtual authenticator and no stand-in for `navigator.credentials`: every passkey
// request any page makes is heard (secret-key-steps.mjs `passkeyEars`), and the walk holds that there was none.
//
// Once at 1280x800 and once at 390x844 (touch), each with a new account and a new key:
//
//   sign up        Home's sign-in, the first way to a new account, the invitation: its "Other options" opens the
//                  vault's window, which asks for the key at once; typed there, and the person is in Home as the
//                  account
//   sign out       Home's own "Sign out": Home as nobody
//   sign in        "Log in to another account", the name, "Other options" under "Log in", the SAME key on the
//                  vault's page: Home as the account again
//   log in as      signed out again, the sign-in page lists the account, and its own row reads "Log in as <name>
//                  with a secret key" by itself (this browser's record says it signs in here with its key; the
//                  small link under the accounts reads "Use a passkey"): the row, and nothing typed but the key
//   a transaction  1 is sent from the wallet after the sign-up and again after each sign-in, signed by the key the
//                  typed secret made: the network takes it only if that is the account's key on the chain
//   passkeys       asked for nowhere, by nobody: 0 requests a person would have been shown
//
//   PSIBASE_HOST=<name> PSIBASE_CA=<the chain's CA directory> node secret-signin.mjs <port>
//
// (With lib.mjs and secret-key-steps.mjs beside it. VIEWS=wide or VIEWS=phone walks one of the two. SEND_TO=<an
// account>: who the 1 is sent to, where the arrival's address does not name who invited.)
import { ENGINE, HOME, T, browser, check, dockEars, done, needsNewAccounts, originOf, rand, root, step } from "./lib.mjs";
import { atHomeAs, logInAsWithSecretKey, newSecretKey, passkeyEars, signInWithSecretKey, signUpWithSecretKey } from "./secret-key-steps.mjs";

const VIEWS = { wide: { viewport: { width: 1280, height: 800 } }, phone: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } };
const views = (process.env.VIEWS ?? "wide,phone").split(",");
for (const view of views) {
    if (!VIEWS[view]) {
        console.error(`VIEWS names ${view}: wide or phone`);
        process.exit(2);
    }
}

await needsNewAccounts("secret-signin.mjs");

const walk = async (view) => {
    const touch = VIEWS[view].hasTouch === true;
    const context = await browser.newContext(VIEWS[view]);
    await dockEars(context);
    const asked = await passkeyEars(context);
    // (A name the network gives for nothing has a digit in it.)
    const A = `k${rand().slice(0, 5)}7${view === "phone" ? "p" : "w"}`;
    const secret = newSecretKey();
    const p = { context, log: [], page: await context.newPage() };
    const went = [];
    context.on("page", (page) => page.on("framenavigated", (f) => f === page.mainFrame() && went.push(f.url())));
    p.page.on("framenavigated", (f) => f === p.page.mainFrame() && went.push(f.url()));
    const press = (locator) => (touch ? locator.tap({ timeout: T }) : locator.click({ timeout: T }));
    const says = async () => (await p.page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
    /**
     * Home's note for an account this browser cannot act as, where it is up: what it reads ("": it is not up). Known
     * by its own element (the dock's note holding a press that carries `data-continue`), never by its words. (Each of
     * the two checks on it was held against a Home built to take this device to hold nobody at that moment: the check
     * fails and says what the note reads.)
     */
    const noteUp = async () =>
        (await p.page.locator("#note:not([hidden]) [data-continue]").first().isVisible().catch(() => false)) ? (await p.page.locator("#note").innerText().catch(() => "")).replace(/\s+/g, " ").trim() || "(a note with no words)" : "";
    const none = (when) => check(asked.prompts().length === 0, `${when}, a passkey was asked for: ${asked.prompts().map((a) => `${a.op} at ${a.at} under ${a.top}`).join("; ")}`);

    /** Whether the walk has typed the wallet's name under "Add an app" (once: a name typed again while the first is looked for ends that asking). */
    let typed = false;
    /** The wallet in Home's dock, as `A`: its frame, with the row of the first token it lists. */
    const wallet = async () => {
        const end = Date.now() + 90000;
        for (;;) {
            const frame = p.page.frames().find((f) => f.parentFrame() === p.page.mainFrame() && f.url().startsWith(originOf("tokens")));
            const row = frame?.locator('main [data-testid="token-row"]').first();
            if (row && (await row.isVisible().catch(() => false))) return { frame, row };
            // (Not one of a new account's apps on this network: the dock's line says so, and frames nothing. Its name
            // typed under "Add an app", then "Add", puts it on the person's Home; its icon there opens it.)
            if (!frame && !typed && (await p.page.locator("#stray").isVisible().catch(() => false))) {
                typed = true;
                await press(p.page.locator("#add-app-field")).catch(() => {});
                await p.page.keyboard.type("tokens", { delay: 10 }).catch(() => {});
                await press(p.page.locator("#add-app-go")).catch(() => {});
            }
            const icon = p.page.locator('#track .slot[data-key="tokens"] .launch');
            if (!frame && typed && (await icon.isVisible().catch(() => false))) await press(icon).catch(() => {});
            // (On one token's own page, where a tap on its row leads: back to the wallet's first screen, by its own link.)
            const back = frame?.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true });
            if (frame && new URL(frame.url()).pathname !== "/" && (await back.isVisible().catch(() => false))) await press(back).catch(() => {});
            check(Date.now() < end, `the wallet did not come up as ${A}: Home says "${(await says()).slice(0, 240)}"`);
            await p.page.waitForTimeout(300);
        }
    };
    const amountOf = async (row) => Number((await row.locator('[data-testid="token-amount"]').innerText()).replace(/,/g, ""));

    /** 1 sent from the wallet. `when`: what put the signing key in this browser. */
    const sendOne = (when) => step(p, `[${ENGINE} ${view}] ${when}, ${A} sends 1 from the wallet: a transaction the network took, and the balance is one less`, async () => {
        // Who it is sent to: whoever invited them (an account the chain has, and not one of the walk's making).
        const to = new URL(went.find((u) => u.startsWith(`${HOME}/?`) && u.includes("welcome=")) ?? `${HOME}/?welcome=`).searchParams.get("welcome") || process.env.SEND_TO;
        check(to, "nobody to send to: the arrival did not name who invited, and SEND_TO is not set");
        await p.page.goto(`${HOME}/@tokens/`);
        const { frame, row } = await wallet();
        const before = await amountOf(row);
        check(Number.isFinite(before) && before >= 1, `the balance reads ${before}: the invitation's gift is not there`);
        await press(frame.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }));
        await press(frame.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }));
        await frame.fill("#send-to", to);
        await frame.fill("#send-amount", "1");
        await frame.fill("#send-memo", `secret key walk ${rand()}`);
        await press(frame.locator("main").getByRole("button", { name: "Send", exact: true }));
        await frame.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
        for (const end = Date.now() + T; ; ) {
            const now = await amountOf((await wallet()).row).catch(() => NaN);
            if (now === before - 1) return `to @${to}: ${before} -> ${now}`;
            check(Date.now() < end, `the wallet said Sent, and the balance is ${now} (it was ${before})`);
            await p.page.waitForTimeout(400);
        }
    });

    await step(p, `[${ENGINE} ${view}] a new person with no passkey device signs up as ${A} with a secret key: "Other options" on the invitation, the key on the vault's page, and they are in Home as themselves`, async () => {
        await p.page.goto(`${HOME}/`);
        await p.page.waitForSelector('#welcome [data-do="sign-in"]', { timeout: T });
        await press(p.page.locator('#welcome [data-do="sign-in"]:visible').first());
        const came = await signUpWithSecretKey({ page: p.page, context, root, name: A, secret, touch });
        p.page = came.page;
        // (The key is what the vault's page asks for first on this road, `other=1`: nothing is "instead" of anything there.)
        check(came.said.title === "Use your secret key", `the key's screen is headed "${came.said.title}"`);
        check(/anyone who has it can use the account/.test(came.said.lede) && came.said.lede.includes(`vault.${root.replace(/:\d+$/, "")}`), `the key's screen says: "${came.said.lede}"`);
        none("signing up");
        return `${came.did.join("; ")}; the screen said "${came.said.lede}"`;
    });

    await sendOne("signed up with the key");

    const signOut = () => step(p, `[${ENGINE} ${view}] ${A} signs out in Home: Home as nobody`, async () => {
        await p.page.goto(`${HOME}/`);
        await p.page.waitForFunction((a) => window.__home?.account === a, A, { timeout: T });
        await press(p.page.locator("#me"));
        await p.page.waitForSelector("#panel-me.open", { timeout: T });
        await press(p.page.locator('#panel-me.open [data-do="sign-out"]:visible').first());
        for (const end = Date.now() + 60000; !(await atHomeAs(p.page, root, null)); ) {
            check(Date.now() < end, `signing out did not end in Home as nobody: ${p.page.url().slice(0, 120)}`);
            if (await p.page.locator("#leave-go").isVisible().catch(() => false)) await press(p.page.locator("#leave-go")).catch(() => {});
            await p.page.waitForTimeout(300);
        }
        none("signing out");
    });
    await signOut();

    await step(p, `[${ENGINE} ${view}] ${A} signs in again with the SAME key: "Other options" under "Log in", the key on the vault's page, and they are in Home as ${A}`, async () => {
        await press(p.page.locator('#welcome [data-do="sign-in"]:visible').first());
        const from = went.length;
        // (Where it does not end in Home as them: the pages the tab went through, in order, are said.)
        const came = await signInWithSecretKey({ page: p.page, root, name: A, secret, touch }).catch((e) => {
            const short = (u) => `${new URL(u).host.split(".")[0]}${new URL(u).pathname}${[...new URL(u).searchParams.keys()].length ? `?${[...new URL(u).searchParams.keys()].join("&")}` : ""}`;
            throw new Error(`${e.message}; the tab went: ${went.slice(from).map(short).join(" > ")}`);
        });
        await p.page.waitForTimeout(2000);
        check(!(await noteUp()), `Home holds up its note that this browser cannot act as them: "${(await noteUp()).slice(0, 200)}"`);
        none("signing in");
        return came.did.join("; ");
    });

    await sendOne("signed in again with the key");

    await signOut();
    await step(p, `[${ENGINE} ${view}] ${A}, signed out, logs in by the account's own row with the SAME key: the row reads "Log in as ${A} with a secret key" by itself, nothing else is pressed, the key on the vault's page, and they are in Home as ${A}`, async () => {
        await press(p.page.locator('#welcome [data-do="sign-in"]:visible').first());
        const from = went.length;
        const came = await logInAsWithSecretKey({ page: p.page, root, name: A, secret, touch }).catch((e) => {
            const short = (u) => `${new URL(u).host.split(".")[0]}${new URL(u).pathname}${[...new URL(u).searchParams.keys()].length ? `?${[...new URL(u).searchParams.keys()].join("&")}` : ""}`;
            throw new Error(`${e.message}; the tab went: ${went.slice(from).map(short).join(" > ")}`);
        });
        check(!(await noteUp()), `Home holds up its note that this browser cannot act as them: "${(await noteUp()).slice(0, 200)}"`);
        none("logging in by the row");
        return came.did.join("; ");
    });

    await sendOne("logged in by the account's row with the key");

    await step(p, `[${ENGINE} ${view}] in the whole walk a passkey was asked for nowhere, by nobody`, async () => {
        none("in the whole walk");
        const silent = asked.all.filter((a) => a.silent);
        return `0 requests a person would be shown${silent.length ? `; ${silent.length} silent look(s) that show nothing: ${[...new Set(silent.map((a) => `${a.op} at ${a.at}`))].join(", ")}` : ", and no silent look either"}`;
    });

    await context.close();
};

for (const view of views) await walk(view);
await done();
