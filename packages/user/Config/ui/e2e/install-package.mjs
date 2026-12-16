// INSTALLING AN APP ON A NETWORK MADE IN PRODUCTION MODE, AS ITS PRODUCER, IN A BROWSER: the chain is made by the
// admin page's Create (the Production set), the producer's account is handed over to a passkey, and the producer is
// in Home (all of that is packages/local/XAdmin/ui/e2e/production-handover.mjs, which this runs first, in this
// process). Then, as that person: Config, its Packages page, an app picked from what the node offers, "Install",
// and whatever the pages ask for after it; until the app's account has code, its service answers, its page is
// served and opens in Home's dock, and Config shows it installed with its version.
//
//   node install-package.mjs <build-dir> <https-port> <chain-dir>
//   PSIBASE_HOST, PSIBASE_CA   as production-handover.mjs
//   INSTALL_APPS               the packages to install, in order (default "Chat,Forum,Mailbox")
//   UPGRADE_WITH_CLI=<dir>     first, on a chain whose Config cannot install (made before this fix): the page's
//                              failure, the producer's signing key exported at the Vault's page (A KEY FILE IS ON
//                              DISK during that), `psibase install --reinstall Packages Config` from <dir> signed
//                              with it, the key file deleted; then the apps, in the browser
//     NODE_PACKAGES=1          (with it) after that upgrade the operator's other act: the files of <dir> are copied
//                              into the directory the RUNNING node serves at /packages (Config reads that one, the
//                              command line reads <dir>); the Packages page then offers what only <dir> had, and
//                              the node is not restarted
//     SAME_VERSION=<names>     (with it) packages the chain has at the version <dir> has, with other contents: what
//                              the Packages page says for each (recorded), and what their sites serve
//     UPGRADE_NAMES=<names>    (with it) what that first command reinstalls, in place of "Packages,Config": the one
//                              command for every chain package that changed
//     REINSTALL_ALSO=<names>   (with it) a second `psibase install --reinstall Packages Config <names>`, timed; what
//                              the sites of SAME_VERSION serve before and after it
//     PAGE_UPDATES=<names>     (with it, or with CHANGED_PACKAGES) packages the chain has at the version the node now
//                              offers, installed from other files: the Packages page must say "Update" for each
//                              (button on) and, under the list, "Some installed packages have changed since they
//                              were installed."; the page's own update brings them forward (their sites serve
//                              other files), with no command line
//     STORE_KEEPS=<accounts>   (with PAGE_UPDATES) apps the store lists before those updates and must still list after
//   CHANGED_PACKAGES=<dir>     on a chain made with this build's Packages and Config and OLDER files of other
//                              packages at the same version: nothing is exported and no command is run; with
//                              NODE_PACKAGES=1 the node's directory is given the files of <dir>, and PAGE_UPDATES
//                              names what the page must then offer and bring forward
//     LISTING_CHECK=<names>    (with it, or with CHANGED_PACKAGES and PAGE_UPDATES: "the command" is then the page's
//                              update) the App Store's cards of these names (e.g. "Wallet,Files,Resources,Symbols":
//                              made by AppStore's own scripts for other packages) and the Wallet row of Home's
//                              account panel: read before the command (recorded) and HELD after it
//     (`psibase list --installed` is asked first: a name of UPGRADE_NAMES the chain does not have is dropped, and said)
//   SIGN_OUT_IN=1              at the end: Home's "Sign out", then "Sign in" as the producer with the passkey: in Home
//                              AS THE PRODUCER (the fault, in WebKit: Home as nobody)
//   CONFIG_OUTSIDE=1           for a chain made before Config listed itself in the App Store: Home then shows
//                              "You were sent a link to config.<network>." / "Open it" (a tab of its own) and the
//                              sign-in page's "Continue as <producer>"; the walk takes that path and says so
// Run from a directory laid out as for production-handover.mjs.
//
// Every press and every passkey prompt is counted and printed with the words of each screen.
// NOT SHOWN: a real passkey device; Safari; a network with more than one producer (the proposal then waits for
// the others).
import path from "node:path";

/**
 * package | the app's account | held to the end state (the others: what was found is printed, nothing fails) |
 * `store`: the package lists itself in the App Store, so the dock must frame it | `asks`: the address its service
 * answers a query at (default /graphql; null: the service has no query, its one answer is its site) | `first`: the
 * app's first screen, answered as a person answers it and held to be usable (FIRST below).
 */
const APPS = {
    Chat: { account: "chat", held: true, store: true, asks: "/pql-schema", first: "chat" },
    Forum: { account: "forum", held: true, store: true },
    Mailbox: { account: "mailbox", held: false },
    Teams: { account: "teams", held: true, store: true, asks: null, first: "teams" },
    Mail: { account: "mail", held: true, store: true, asks: "/pql-schema", first: "mail" },
};
const wanted = (process.env.INSTALL_APPS ?? "Chat,Forum,Mailbox").split(",").map((name) => name.trim()).filter(Boolean);

globalThis.walkOnAsProducer = async (given) => {
    const { p, page, W, one, lib, root, host, PRODUCER, stuck, shot, chainDir } = given;
    // INSTALL_HOLD=<dir> (while this walk is being written): the browser, with the producer's passkey, and the chain
    // are kept; each time <dir>/go is written this file is loaded again and walked from here; <dir>/stop ends it.
    const HOLD = process.env.INSTALL_HOLD;
    if (HOLD && !given.held) {
        const fs = await import("node:fs");
        for (let seen = 0; !fs.existsSync(path.join(HOLD, "stop")); await new Promise((r) => setTimeout(r, 1000))) {
            const at = fs.existsSync(path.join(HOLD, "go")) ? fs.statSync(path.join(HOLD, "go")).mtimeMs : 0;
            if (at === seen) continue;
            seen = at;
            globalThis.walkHeld = true;
            process.env.INSTALL_APPS = fs.readFileSync(path.join(HOLD, "go"), "utf8").trim() || "Chat";
            await import(`./install-package.mjs?again=${at}`);
            await globalThis.walkOnAsProducer({ ...given, held: true }).catch((e) => console.log(`HOLD: ${e.stack}`));
            console.log(`HOLD ROUND DONE ${at}`);
        }
        return;
    }
    const { step, check, frameOf, HOME, T } = lib;
    const words = async (of, n = 600) => (await of.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim().slice(0, n);
    const pause = (ms) => page.waitForTimeout(ms);
    /** Every transaction this browser pushed, and what the node answered. */
    const pushes = [];
    p.context.on("response", async (response) => {
        if (response.request().method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
        const entry = { status: response.status(), bytes: response.request().postDataBuffer()?.length ?? 0, text: "", when: Date.now() };
        pushes.push(entry);
        entry.text = (await response.text().catch(() => "")).replace(/\s+/g, " ").slice(0, 300);
    });
    const toastsOf = async (of) => (await of.locator("[data-sonner-toast]").allInnerTexts().catch(() => [])).map((t) => t.replace(/\s+/g, " ").trim());

    /** What Home asked before it showed Config, and what was pressed for it. */
    const asked = [];
    /**
     * Config, at one of its pages. WHERE IT IS SHOWN IS FOUND, NOT ASSUMED: a frame of Home's dock, or (Config is not
     * in the dock's list, and Home offers "Open it") a tab of its own at config.<network>. `where` says which.
     */
    const added = new Set();
    /**
     * ANOTHER APP'S QUESTION, WHICH HOME PUTS ON TOP of the app that asked (Profiles: may the app read names; Files:
     * room for the app in the person's files): the person reads it and allows it. Its words are kept in `did`.
     */
    const answerOnTop = async (did) => {
        const ask = page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host.endsWith(`.${root}`) && new URL(f.url()).pathname === "/approve.html");
        // (Home gives the page on top no press for a moment after it appears: `.hold`.)
        if (!ask || !(await page.locator("#ask:not([hidden]):not(.hold)").isVisible().catch(() => false)) || !(await ask.locator("#allow").isVisible().catch(() => false))) return false;
        const label = (await ask.locator("#allow").innerText().catch(() => "")).replace(/\s+/g, " ").trim();
        if (!label) return false;
        const from = new URL(ask.url()).host.split(".")[0];
        const says = (await ask.locator("#asks").innerText().catch(() => "")).replace(/\s+/g, " ").trim() || (await words(ask, 300));
        await ask.locator("#allow").click().catch(() => {});
        did.push(`Home put a question of ${from} on top: "${says}"; pressed "${label}"`);
        for (const gone = Date.now() + 60000; Date.now() < gone && page.frames().includes(ask) && !ask.isDetached(); ) await pause(200);
        return true;
    };
    /**
     * AN APP'S FIRST SCREEN, ANSWERED AS A PERSON ANSWERS IT, the plainest way: `it` is the app's frame in the dock.
     * Each returns what the screen said and what was pressed; each throws with the page's own words where the
     * screen is not usable. Questions other apps put on top meanwhile are allowed (`did`).
     */
    const until = async (what, done, did, of, ms = 120000) => {
        for (const end = Date.now() + ms; !(await done().catch(() => false)); await pause(250)) {
            await answerOnTop(did);
            if (Date.now() > end) throw new Error(`${what} did not come in ${ms / 1000} s; pressed: ${did.join(", ") || "nothing"}; the page says: "${await words(of, 400)}"`);
        }
    };
    const FIRST = {
        // Teams, with no team yet, opens on "Create a team": a name typed, "Create team"; the team then opens.
        teams: async (it, did) => {
            await until("Teams' page (its #app no longer busy)", async () => (await it.locator("#app:not([aria-busy])").count()) === 1, did, it);
            const cannot = (await it.locator("#cannot-start").innerText({ timeout: 500 }).catch(() => "")).replace(/\s+/g, " ").trim();
            check(cannot === "", `Teams could not start: "${cannot}"`);
            const name = it.locator('.card input[name="team"]');
            const side = async () => (await it.locator(".side h1").innerText({ timeout: 500 }).catch(() => "")).replace(/\s+/g, " ").trim();
            if (!(await name.isVisible().catch(() => false))) {
                check((await side()) !== "", `Teams shows neither "Create a team" nor a team: "${await words(it, 300)}"`);
                return `Teams opened on the team "${await side()}" (made in an earlier round)`;
            }
            const asked = await words(it, 200);
            const TEAM = "Operators";
            await name.click();
            await name.pressSequentially(TEAM);
            const create = it.locator(".card .primary");
            const label = (await create.innerText()).replace(/\s+/g, " ").trim();
            await create.click();
            did.push(`typed "${TEAM}" as the team's name`, `pressed "${label}"`);
            await until(`the team ${TEAM}`, async () => (await side()) === TEAM && (await it.locator(".card").count()) === 0, did, it, 180000).catch(async (e) => {
                throw new Error(`${e.message}; the form says: "${(await it.locator(".card .problem").innerText({ timeout: 500 }).catch(() => "")).replace(/\s+/g, " ").trim()}"`);
            });
            return `the first screen asked: "${asked}"; then: "${await words(it, 160)}"`;
        },
        // Chat, never set up for the account, opens on "Set up Chat" with one button; the conversations then show.
        chat: async (it, did) => {
            const gate = it.locator('[data-testid^="gate-"]:not([data-testid="gate-starting"])').first();
            const shell = it.locator('[data-testid="shell"]');
            await until("Chat's first screen", async () => (await gate.isVisible()) || (await shell.isVisible()), did, it);
            if (await shell.isVisible().catch(() => false)) return `Chat opened on its conversations (set up in an earlier round): "${await words(it, 120)}"`;
            const asked = await words(it, 200);
            check((await gate.getAttribute("data-testid")) === "gate-setup", `Chat's first screen is not "Set up Chat": "${asked}"`);
            const button = gate.locator("button.primary");
            const label = (await button.innerText()).replace(/\s+/g, " ").trim();
            await button.click();
            did.push(`pressed "${label}"`);
            // (Whatever stands between: Files' question on top is allowed; a screen that offers to ask again is pressed once.)
            let again = 0;
            await until("Chat's conversations", async () => {
                if (await shell.isVisible()) return true;
                const now = await gate.getAttribute("data-testid", { timeout: 500 }).catch(() => null);
                check(now !== "gate-error", `Chat says: "${await words(it, 300)}"`);
                const retry = gate.locator("button.primary");
                if (now === "gate-grant" && again < 3 && !(await page.locator("#ask:not([hidden])").isVisible().catch(() => false)) && (await retry.isEnabled().catch(() => false))) {
                    const word = (await retry.innerText()).replace(/\s+/g, " ").trim();
                    did.push(`Chat said: "${await words(it, 200)}"; pressed "${word}"`);
                    await retry.click().catch(() => {});
                    again++;
                }
                return false;
            }, did, it, 180000);
            return `the first screen asked: "${asked}"; then: "${await words(it, 160)}"`;
        },
        // Mail asks nothing first: its folders and "Compose", which opens a new letter and is put away again.
        mail: async (it, did) => {
            const compose = it.locator(".mail .compose-button");
            await until("Mail's folders", async () => (await compose.isVisible()) && (await compose.isEnabled()), did, it);
            const first = await words(it, 200);
            await compose.click();
            did.push('pressed "Compose"');
            await until("Mail's new letter", async () => (await it.locator('.mail[data-view="compose"]').count()) === 1, did, it, 30000);
            const letter = await words(it, 160);
            const away = it.getByRole("button", { name: "Discard", exact: true });
            const label = (await away.innerText()).replace(/\s+/g, " ").trim();
            await away.click();
            did.push(`pressed "${label}"`);
            await until("Mail's folders again", async () => (await it.locator('.mail[data-view="list"]').count()) === 1, did, it, 30000);
            return `the first screen asked nothing: "${first}"; "Compose" showed: "${letter}"`;
        },
    };
    const shownNow = (account) => frameOf(page, account) ?? (new URL(page.url()).host === `${account}.${root}` ? page : undefined);
    /**
     * An app's page, as a person in Home gets to it: `home.<network>/@<account>/`, and whatever is asked after.
     * Returns where it is shown (a frame of the dock, or the tab itself at the app's own address) once `ready(it)`.
     */
    const arrive = async (account, ready, did) => {
        if (!shownNow(account)) await page.goto(`${HOME}/@${account}/`);
        let shown;
        for (const end = Date.now() + 90000; ; ) {
            shown = shownNow(account);
            if (shown && (await ready(shown).catch(() => false))) break;
            // (An app the store does not list: Home says "You were sent a link to <account>.<network>." with one press.)
            const open = page.locator("#stray-open");
            const at = new URL(page.url()).host;
            const go = page.locator("button.si-btn", { hasText: `Continue as ${PRODUCER}` }).first();
            if (!shown && (await open.isVisible().catch(() => false))) {
                did.push(`Home said: "${(await words(page, 300)).replace(/^.*?(Welcome)/, "$1")}"`);
                // THE PRESS OPENS THE APP IN A TAB OF ITS OWN. Chromium's virtual passkey device is one tab's, so the walk
                // reads where that tab went, closes it, and goes to the same address in the tab that has the device.
                const [tab] = await Promise.all([p.context.waitForEvent("page", { timeout: T }), open.click()]);
                await tab.waitForLoadState("domcontentloaded").catch(() => {});
                const to = tab.url();
                check(new URL(to).host === `${account}.${root}`, `"Open it" opened ${to}`);
                await tab.close();
                did.push(`pressed "Open it": a new tab at ${new URL(to).host}${new URL(to).pathname}`);
                await page.goto(to);
            } else if (!shown && at === `supervisor.${root}` && (await go.isVisible().catch(() => false))) {
                // (The app's own address asks which account it is opened as: the sign-in page.)
                did.push(`the sign-in page said: "${await words(page, 160)}"`);
                await go.click().catch(() => {});
                did.push(`pressed "Continue as ${PRODUCER}"`);
                await pause(1500);
            } else if (!shown && at === `vault.${root}` && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = (await page.locator("#act").innerText().catch(() => "")).trim();
                await page.click("#act").catch(() => {});
                did.push(`the Vault's page: pressed "${label}"`);
                await pause(1500);
            }
            // (An app the store lists and the person has not added: the dock shows its page in the App Store, with the
            // line "You were sent a link to <name>. Add it to open the link."; the store's own "Add" adds it.)
            const store = frameOf(page, "appstore");
            if (!shown && store && new URL(page.url()).pathname.startsWith(`/@appstore/app/${account}`) && !added.has(account)) {
                const add = store.getByRole("button", { name: /^Add\b/ }).first();
                if (await add.isVisible().catch(() => false)) {
                    did.push(`Home said: "${(await words(page, 300)).replace(/^.*?(You were sent)/, "$1")}"; the App Store's page of the app: "${await words(store, 160)}"`);
                    const label = (await add.innerText()).replace(/\s+/g, " ").trim();
                    await add.click().catch(() => {});
                    added.add(account);
                    did.push(`pressed "${label}" on the App Store's page`);
                    await pause(1500);
                }
            }
            await answerOnTop(did);
            if (Date.now() > end) await stuck(`${account} did not come up (${shown ? `${shown.url().slice(0, 100)}: ${await words(shown, 300)}` : "no frame of the dock and not the tab itself"})`, [`went to ${HOME}/@${account}/`, ...did]);
            await pause(300);
        }
        return { shown, docked: shown === frameOf(page, account) };
    };
    /** Config, at one of its pages; `asked` gets what it took to get there, and where Config is shown when that changes. */
    let where = "";
    let outsideOk = process.env.CONFIG_OUTSIDE === "1";
    const configAt = async (title) => {
        const { shown, docked } = await arrive("config", (it) => it.getByRole("link", { name: title, exact: true }).first().isVisible(), asked);
        const now = docked ? "in Home's dock" : `in a tab of its own (${new URL(shown.url()).host}), outside the dock`;
        if (now !== where) asked.push(`Config is shown ${now}`), (where = now);
        // CONFIG IS ONE OF THE NETWORK'S APPS: its package lists itself in the App Store, so the dock opens it. (The
        // fault: a producer sent out of Home to config.<network> in a tab of its own, and asked there which account.)
        // CONFIG_OUTSIDE=1: a chain made before Config listed itself, where that longer path is the only one.
        check(docked || outsideOk, `Config is shown ${now}: ${asked.join(", ")}`);
        await shown.getByRole("link", { name: title, exact: true }).first().click();
        return shown;
    };
    /** A package's row on the Packages page: its version and its button's word. */
    const rowOf = async (frame, name) => {
        const row = frame.locator("div.rounded-sm.border").filter({ has: frame.locator(`div:text-is("${name}")`) }).first();
        if (!(await row.isVisible().catch(() => false))) return null;
        return { row, version: (await row.locator("div.text-sm").last().innerText()).trim(), button: (await row.locator("button.rounded-sm.border").innerText()).replace(/\s+/g, " ").trim() };
    };

    // UPGRADE_WITH_CLI=<dir>: A CHAIN WHOSE CONFIG CANNOT INSTALL ANYTHING (it was made before the install was one
    // call for each step: "Failed installing: vault-signal"), so it cannot install the Config that can. The way out,
    // walked: the page fails as it does on such a chain; the producer exports their signing key at the Vault's page
    // (a key file ON DISK from there to the end of the upgrade); the command line, signing with it, installs
    // Packages and Config from <dir> (which holds them and index.json); the key file is deleted. The apps are then
    // installed in the browser as on any chain.
    const WITH_CLI = Boolean(process.env.UPGRADE_WITH_CLI);
    const NEWER = process.env.UPGRADE_WITH_CLI ?? process.env.CHANGED_PACKAGES;
    if (NEWER && !given.held) {
        const fs = await import("node:fs");
        const { execFile } = await import("node:child_process");
        const { handOff } = given;
        const exported = path.join(chainDir, `${PRODUCER}.active.pem`);
        const node = ["-a", `https://${host}:${handOff.network.httpsPort}/`, "--ca", handOff.network.caCert];
        const P = (args) => new Promise((resolve) => execFile(handOff.tools.psibase, args, { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), said: `${out}${err}` })));
        const lastWords = (said) => said.split("\n").map((l) => l.trim()).filter(Boolean).slice(-4).join(" | ").slice(0, 700);
        const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
        if (WITH_CLI) outsideOk = true;

        if (WITH_CLI) await step(p, `ON A CHAIN WITH THE CONFIG OF BEFORE: Config (outside the dock), Packages, ${wanted[0]}'s "Install", the install button: the page says "Failed installing" and nothing is installed`, async () => {
            const config = await configAt("Packages");
            const did = asked.splice(0);
            let row;
            for (const end = Date.now() + 60000; !(row = await rowOf(config, wanted[0])); ) {
                if (Date.now() > end) throw new Error(`the Packages page has no row for ${wanted[0]}; it says: ${await words(config)}`);
                await pause(300);
            }
            await row.row.locator("button.rounded-sm.border").click();
            const install = config.getByRole("button", { name: /^Install \d+ packages$/ });
            for (const end = Date.now() + 30000; await install.isDisabled().catch(() => true); ) {
                if (Date.now() > end) throw new Error(`the install button stayed off: ${await words(config)}`);
                await pause(300);
            }
            await install.click();
            let ended;
            for (const end = Date.now() + 120000; !ended; await pause(250)) {
                ended = (await toastsOf(page)).find((t) => /Installed package|Proposed package installation|Failed installing/.test(t));
                if (Date.now() > end) throw new Error(`the page said nothing final in 120 s: ${await words(config, 300)}`);
            }
            check(/Failed installing/.test(ended), `this chain's Config installed ${wanted[0]} ("${ended}"): it is not a chain with the Config of before, and this walk shows nothing`);
            return `${did.join(", ")}; the page said: "${ended}"`;
        }, false);

        if (WITH_CLI) await step(p, `AS ${PRODUCER}, AT THE KEYS SCREEN: "Export signing key", the passkey touched at the Vault's page, and the key file the page gives is SAVED (a key is on disk from here to the end of the upgrade)`, async () => {
            // (As production-handover.mjs walks it with EXPORT_UPGRADE.)
            const before = { ...W.touched };
            await page.goto(`https://supervisor.${root}/sign-in.html?step=manage&app=home&path=%2F`);
            const did = [`went to the sign-in page's accounts screen (${new URL(page.url()).pathname}?step=manage)`];
            let pressed = false;
            for (const end = Date.now() + 120000; !(await seen("#export-download")); ) {
                if (Date.now() > end) await stuck("the Vault's page did not show the signing key", did);
                const button = page.getByRole("button", { name: /Export signing key/ }).first();
                const at = new URL(page.url()).host;
                if (!pressed && at === `supervisor.${root}` && (await button.isVisible().catch(() => false))) {
                    await button.click();
                    pressed = true;
                    did.push('pressed "Export signing key"');
                } else if (at === `vault.${root}` && (await seen("#act:not([hidden])"))) {
                    const label = (await page.locator("#act").innerText().catch(() => "")).trim();
                    await page.click("#act").catch(() => {});
                    did.push(`the Vault's page: pressed "${label}"`);
                }
                await pause(300);
            }
            check(new URL(page.url()).host === `vault.${root}`, `the key is shown at ${new URL(page.url()).host}, not at the Vault's page`);
            const warn = (await page.locator("#export-warn").innerText()).replace(/\s+/g, " ").trim();
            const label = (await page.locator("#export-download").innerText().catch(() => "")).trim();
            const [download] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#export-download")]);
            did.push(`pressed "${label}"`);
            check(download.suggestedFilename() === `${PRODUCER}.active.pem`, `the file is named ${download.suggestedFilename()}`);
            await download.saveAs(exported);
            fs.chmodSync(exported, 0o600);
            const text = fs.readFileSync(exported, "utf8");
            check(/^-----BEGIN PRIVATE KEY-----\n[A-Za-z0-9+/=\n]+-----END PRIVATE KEY-----\n$/.test(text), "the file is not a PEM private key in the clear");
            return `${did.join("; ")}; passkey prompts: made ${W.touched.create - before.create}, used ${W.touched.get - before.get}; the page warns: "${warn.slice(0, 200)}"; the file: ${download.suggestedFilename()}, ${text.length} bytes, a PEM private key with no password`;
        });

        const named = (v) => (process.env[v] ?? "").split(",").map((n) => n.trim()).filter(Boolean);
        const SAME = named("SAME_VERSION");
        const ALSO = named("REINSTALL_ALSO");
        const UPDATES = named("PAGE_UPDATES");
        const { createHash } = await import("node:crypto");
        const https = await import("node:https");
        const zlib = await import("node:zlib");
        /**
         * What a package's site serves NOW, as this browser is served it: the page and every script and style sheet it
         * names, hashed together. (Two builds of one package serve different files; the chain keeps no hash to ask.)
         */
        const SITES = { Home: `${HOME}/`, Supervisor: `https://supervisor.${root}/sign-in.html`, Vault: `https://vault.${root}/`, CommonApi: `${HOME}/common/common-lib.js`, Config: `https://config.${root}/` };
        const get = async (url, post) => {
            const u = new URL(url);
            const cookie = (await p.context.cookies(url).catch(() => [])).map((c) => `${c.name}=${c.value}`).join("; ");
            return new Promise((resolve) => {
                const req = https.request({ host: "127.0.0.1", port: u.port, path: u.pathname + u.search, method: post ? "POST" : "GET", servername: u.hostname, rejectUnauthorized: false, timeout: 30000, headers: { Host: u.host, Accept: "*/*", "Accept-Encoding": "br, gzip", ...(post ? { "Content-Type": "application/graphql", "Content-Length": Buffer.byteLength(post) } : {}), ...(cookie ? { Cookie: cookie } : {}) } }, (r) => {
                    const chunks = [];
                    r.on("data", (c) => chunks.push(c));
                    r.on("end", () => {
                        const sent = Buffer.concat(chunks);
                        const how = r.headers["content-encoding"];
                        let body = sent;
                        try {
                            body = how === "br" ? zlib.brotliDecompressSync(sent) : how === "gzip" ? zlib.gunzipSync(sent) : sent;
                        } catch {
                            // (hashed as sent)
                        }
                        resolve({ status: r.statusCode, body });
                    });
                });
                req.on("timeout", () => req.destroy(new Error("no answer in 30 s")));
                req.on("error", (e) => resolve({ status: 0, body: Buffer.from(String(e.message)) }));
                req.end(post);
            });
        };
        const served = async (name) => {
            const at = SITES[name];
            if (!at) return "(no address of this package is read)";
            // (A site's files are stored compressed and sent only that way: asked for so, and opened here.)
            // (Asked of the node's own listener with the host's name and this browser's cookies: a name under
            // .localhost is the browser's to resolve, not this process's.)
            const first = await get(at);
            if (first.status !== 200) return `status ${first.status} (${first.body.toString("utf8").replace(/\s+/g, " ").slice(0, 60)})`;
            const hash = createHash("sha256").update(first.body);
            const linked = [...new Set([...first.body.toString("utf8").matchAll(/(?:src|href)="([^"]+\.(?:js|css))"/g)].map((m) => new URL(m[1], at).href))].filter((u) => new URL(u).host === new URL(at).host).sort();
            for (const url of linked) {
                const r = await get(url);
                hash.update(`${new URL(url).pathname} ${r.status}`).update(r.body);
            }
            return `${hash.digest("hex").slice(0, 12)} (${1 + linked.length} files)`;
        };
        /**
         * STORE_KEEPS=<accounts>: apps the store must still list after their packages are brought forward. (The fault:
         * a listing counts only while the listed folder is what it was; an app listed by another package's script is
         * out of the store, and off Home, once its own package is installed again with other contents.)
         */
        const KEEPS = named("STORE_KEEPS");
        const inStore = async () => {
            const out = {};
            for (const account of KEEPS) {
                const r = await get(`https://appstore.${root}/graphql`, `query { app(account: "${account}") { card { account name } } }`);
                let said;
                try { said = JSON.parse(r.body.toString("utf8")); } catch { said = null; }
                out[account] = r.status === 200 && said?.data ? (said.data.app ? `"${said.data.app.card.name}"` : "not listed") : `status ${r.status} (${r.body.toString("utf8").replace(/\s+/g, " ").slice(0, 80)})`;
            }
            return out;
        };
        const servedOf = async (names) => Object.fromEntries(await Promise.all(names.map(async (n) => [n, await served(n)])));
        const servedAll = () => servedOf(SAME);
        const rowsSaid = async (config) => {
            const out = [];
            for (const n of SAME) {
                let row;
                for (const end = Date.now() + 30000; !(row = await rowOf(config, n)) && Date.now() < end; ) await pause(300);
                out.push(`${n}: ${row ? `"${row.button}" ${row.version}${(await row.row.locator("button.rounded-sm.border").isDisabled().catch(() => false)) ? " (the button is off)" : ""}` : "no row"}`);
            }
            return out.join("; ");
        };

        // LISTING_CHECK: what the App Store shows as cards, what its query lists, and the Wallet row of Home's panel.
        const LISTED = named("LISTING_CHECK");
        const listingNow = async () => {
            await page.goto(`${HOME}/@appstore/`);
            let cards = [], last = "", since = Date.now(), s;
            for (const end = Date.now() + 60000; Date.now() < end; await pause(500)) {
                await answerOnTop([]);
                s = frameOf(page, "appstore");
                if (!s) continue;
                const more = s.locator('[data-testid="more"]');
                if (await more.isVisible().catch(() => false)) await more.click().catch(() => {});
                cards = (await s.locator('[data-testid="cards"] [data-testid="app-card"]').allInnerTexts().catch(() => [])).map((t) => t.replace(/\s+/g, " ").trim());
                const key = cards.join("|");
                if (key !== last) (last = key), (since = Date.now());
                else if (cards.length && Date.now() - since > 4000) break;
            }
            const said = s ? await words(s, 300) : "(the dock has no frame of the App Store)";
            const query = s ? await s.evaluate(async () => { const r = await fetch("/graphql", { method: "POST", credentials: "include", headers: { "Content-Type": "application/graphql", Accept: "application/json" }, body: "query { apps(first: 48) { edges { node { account name } } } }" }); return { status: r.status, text: (await r.text()).slice(0, 4000) }; }).catch((e) => ({ status: 0, text: String(e.message) })) : { status: 0, text: "" };
            let listed = [];
            try { listed = JSON.parse(query.text).data.apps.edges.map((e) => `${e.node.account} "${e.node.name}"`); } catch { listed = [`(status ${query.status}: ${query.text.replace(/\s+/g, " ").slice(0, 160)})`]; }
            // (Home's account panel: the Wallet row is drawn only while the store lists the wallet; its amount is read by the page.)
            await page.goto(`${HOME}/`);
            let wallet = "(no row)";
            for (const end = Date.now() + 30000; Date.now() < end; await pause(500)) {
                if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await page.click("#me").catch(() => {});
                const row = page.locator("#panel-me.open #me-money");
                if (await row.isVisible().catch(() => false)) {
                    wallet = (await row.innerText().catch(() => "")).replace(/\s+/g, " ").trim();
                    if (/\d/.test(wallet)) break;
                }
            }
            await page.keyboard.press("Escape").catch(() => {});
            const has = Object.fromEntries(LISTED.map((n) => [n, cards.some((c) => new RegExp(`^${n}\\b`).test(c))]));
            return { cards, has, listed, wallet, said };
        };
        const listingSaid = (l) => `the App Store's cards: ${l.cards.map((c) => `"${c.slice(0, 40)}"`).join(", ") || `none (the page says: "${l.said}")`}; its query lists: ${l.listed.join(", ")}; Home's account panel, the Wallet row: "${l.wallet}"`;
        // (Before whatever brings the packages forward: the command with UPGRADE_WITH_CLI, the Packages page with CHANGED_PACKAGES.)
        const BRINGS = WITH_CLI ? "THE COMMAND" : "THE PAGE'S UPDATE";
        if (LISTED.length)
            await step(p, `BEFORE ${BRINGS} (RECORDED: nothing is held): the App Store's cards (${LISTED.join(", ")}) and the Wallet row of Home's account panel, on the chain as it was made`, async () => {
                given.listingBefore = await listingNow();
                return listingSaid(given.listingBefore);
            }, false);

        let token = "";
        // (UPGRADE_NAMES: the one command an operator runs for every chain package that changed, from the chain as it was.)
        const FIRST_NAMES = named("UPGRADE_NAMES").length ? named("UPGRADE_NAMES") : ["Packages", "Config"];
        const firstMoves = SAME.filter((n) => FIRST_NAMES.includes(n) && SITES[n]);
        if (WITH_CLI) await step(p, `THE COMMAND LINE, signing with that file: \`psibase login\`, then \`psibase install --reinstall ${FIRST_NAMES.join(" ")}\` from the newer packages: taken by the chain${firstMoves.length ? `; the sites of ${firstMoves.join(", ")} then serve other files than before` : ""}`, async () => {
            // (The faults: a key file the tool does not take; the exported key not an authority for the network's packages.)
            const login = await P(["login", ...node, "--sign", exported, PRODUCER]);
            check(login.code === 0, `psibase login was refused: ${lastWords(login.said)}`);
            token = login.out.trim().split("\n").filter(Boolean).pop() ?? "";
            check(token.length > 20, `psibase login printed no token: ${lastWords(login.said)}`);
            // `psibase list --installed` FIRST: a name the chain does not have is not asked for (and is said).
            const have = await P(["list", ...node, "--token", token, "--installed"]);
            check(have.code === 0, `psibase list --installed was refused: ${lastWords(have.said)}`);
            const installed = new Set(have.out.split(/\s+/).map((w) => w.trim()).filter(Boolean));
            const dropped = FIRST_NAMES.filter((n) => !installed.has(n));
            const NAMES = FIRST_NAMES.filter((n) => installed.has(n));
            given.listSaid = `psibase list --installed named ${installed.size} words (${have.out.replace(/\s+/g, " ").trim().slice(0, 1500)}); DROPPED from the command as not installed: ${dropped.join(", ") || "none"}`;
            check(NAMES.length > 0, `none of ${FIRST_NAMES.join(", ")} is installed: ${given.listSaid}`);
            const before = firstMoves.length ? await servedAll() : {};
            const started = Date.now();
            const r = await P(["install", ...node, "--token", token, "--package-source", NEWER, "--reinstall", "-y", "--sign", exported, ...NAMES]);
            const seconds = Math.round((Date.now() - started) / 1000);
            check(r.code === 0, `the upgrade was refused: ${lastWords(r.said)}`);
            const after = firstMoves.length ? await servedAll() : {};
            const unread = firstMoves.filter((n) => before[n].startsWith("status") || after[n].startsWith("status"));
            check(unread.length === 0, `what ${unread.join(", ")} serves could not be read: ${unread.map((n) => `${n} ${before[n]} -> ${after[n]}`).join(", ")}`);
            const stayed = firstMoves.filter((n) => before[n] === after[n]);
            check(stayed.length === 0, `--reinstall left the site of ${stayed.join(", ")} as it was: ${stayed.map((n) => `${n} ${before[n]}`).join(", ")}`);
            const replaced = r.said.split("\n").filter((l) => /^\s*(Reinstall|Install|Upgrade|Replace)\b/i.test(l)).map((l) => l.trim());
            return `psibase login -a https://${host}:<port>/ --ca <ca.pem> --sign ${PRODUCER}.active.pem ${PRODUCER} (a token of ${token.length} characters); psibase install -a … --ca … --token <token> --package-source <dir> --reinstall -y --sign ${PRODUCER}.active.pem ${NAMES.join(" ")}: status 0 in ${seconds} s; ${given.listSaid}; it said: ${replaced.join(" | ").slice(0, 900)}; its last words: ${lastWords(r.said)}${firstMoves.length ? `; served before -> after: ${firstMoves.map((n) => `${n} ${before[n]} -> ${after[n]}`).join(", ")}` : ""}`;
        });

        if (WITH_CLI && LISTED.length)
            await step(p, `AFTER THE COMMAND: the App Store still has the cards ${LISTED.join(", ")}, and Home's account panel still shows the Wallet row with an amount`, async () => {
                // (The fault: a card made by AppStore's scripts for another package's site, which counts only while that
                // site is what it was when listed: the package installed again with other contents, and the card gone.)
                const now = await listingNow();
                const gone = LISTED.filter((n) => !now.has[n]);
                const said = `${listingSaid(now)}; BEFORE the command: ${given.listingBefore ? listingSaid(given.listingBefore) : "(not read)"}`;
                check(gone.length === 0, `the App Store has no card for ${gone.join(", ")} after the command; ${said}`);
                check(/\d/.test(now.wallet), `Home's account panel shows no Wallet row with an amount after the command; ${said}`);
                return said;
            }, false);

        // (From here the chain has the Config that lists itself: the dock opens it.)
        outsideOk = process.env.CONFIG_OUTSIDE === "1";
        if (process.env.NODE_PACKAGES === "1")
            await step(p, `THE NODE'S OWN PACKAGE DIRECTORY (${handOff.tools.packages}), which Config reads at /packages, is given the files of the newer build WHILE THE NODE RUNS: the Packages page, which offered no ${wanted.filter((n) => !fs.existsSync(path.join(handOff.tools.packages, `${n}.psi`))).join(" or ") || "(nothing was missing)"}, then offers it, and the node was not restarted`, async () => {
                // (The fault: a node that reads its package list once, at its start; the operator would then have to restart.)
                const missing = wanted.filter((n) => !fs.existsSync(path.join(handOff.tools.packages, `${n}.psi`)));
                const pid = handOff.node.pid;
                // (Home loaded again. A load that does not end is said with what the tab was waiting for: its frames, and
                // every request of this browser that had no answer yet.)
                const waiting = new Map();
                const wasSent = (r) => waiting.set(r, Date.now());
                const wasAnswered = (r) => waiting.delete(r);
                p.context.on("request", wasSent), p.context.on("requestfinished", wasAnswered), p.context.on("requestfailed", wasAnswered);
                await page.goto(`${HOME}/`).catch(async (e) => {
                    const now = Date.now();
                    const states = await Promise.all(page.frames().map(async (f) => `${f.url().slice(0, 100)} [${await Promise.race([f.evaluate(() => document.readyState), new Promise((r) => setTimeout(() => r("no answer in 2 s"), 2000))]).catch(() => "not readable")}]`));
                    throw new Error(`${e.message.split("\n")[0]} at ${HOME}/; the tab is at ${page.url()}; frames: ${states.join(", ")}; requests with no answer: ${[...waiting].map(([r, at]) => `${r.method()} ${r.url().slice(0, 120)} (${r.resourceType()}, ${Math.round((now - at) / 1000)} s)`).join(", ") || "none"}`);
                });
                p.context.off("request", wasSent), p.context.off("requestfinished", wasAnswered), p.context.off("requestfailed", wasAnswered);
                let config = await configAt("Packages");
                const did = asked.splice(0);
                await pause(3000);
                const beforeRows = [];
                for (const n of missing) beforeRows.push(`${n}: ${(await rowOf(config, n)) ? "a row" : "no row"}`);
                check(missing.every((_, i) => beforeRows[i].endsWith("no row")), `the page already offers what the node's directory does not hold: ${beforeRows.join(", ")}`);
                // A CHAIN COMPARES EQUAL TO THE DIRECTORY IT WAS MADE FROM: before the newer files are there, nothing is
                // offered as an update. (The fault: a boot that records no hash, or another one than the index states.)
                let equal = "";
                if (!WITH_CLI && UPDATES.length) {
                    const rows = [];
                    for (const n of UPDATES) rows.push(`${n} "${(await rowOf(config, n))?.button ?? "no row"}"`);
                    check(rows.every((r) => r.endsWith('"Up to date"')), `on the chain as it was made, from the directory it was made from, the Packages page says ${rows.join(", ")}`);
                    equal = `; with the directory the chain was made from the page said ${rows.join(", ")}`;
                }
                const files = fs.readdirSync(NEWER).filter((f) => f.endsWith(".psi"));
                for (const f of files) fs.copyFileSync(path.join(NEWER, f), path.join(handOff.tools.packages, f));
                // (The list last, and whole at once: a reader sees the old list or the new one.)
                fs.copyFileSync(path.join(NEWER, "index.json"), path.join(handOff.tools.packages, "index.json.new"));
                fs.renameSync(path.join(handOff.tools.packages, "index.json.new"), path.join(handOff.tools.packages, "index.json"));
                let how = "as the page stood";
                const offered = async () => (await Promise.all(missing.map((n) => rowOf(config, n)))).every(Boolean);
                for (const end = Date.now() + 15000; !(await offered()) && Date.now() < end; ) await pause(500);
                if (!(await offered())) {
                    how = "after the page was loaded again";
                    await page.reload();
                    config = await configAt("Packages");
                    for (const end = Date.now() + 60000; !(await offered()) && Date.now() < end; ) await pause(500);
                }
                check(await offered(), `the Packages page still has no row for ${missing.join(", ")}: ${await words(config, 300)}`);
                let alive = true;
                try { process.kill(pid, 0); } catch { alive = false; }
                check(alive, `the node (pid ${pid}) is not running any more`);
                return `${did.join(", ")}; before: ${beforeRows.join(", ") || "nothing was missing"}${equal}; ${files.length} .psi files and index.json copied into ${handOff.tools.packages}; the rows came ${how}; the node is the same process (pid ${pid})`;
            }, false);

        if (SAME.length)
            await step(p, `PACKAGES THE CHAIN HAS AT THE SAME VERSION AS THE NEWER BUILD, WITH OTHER CONTENTS (${SAME.join(", ")}): what Config's Packages page, loaded again, says for each (RECORDED: nothing is held), and what their sites serve now`, async () => {
                // (Loaded again: the page reads what the node offers once, as it loads.)
                await page.goto(`${HOME}/`);
                const config = await configAt("Packages");
                asked.length = 0;
                const rows = await rowsSaid(config);
                given.servedBefore = await servedAll();
                return `the Packages page: ${rows}; served now: ${SAME.map((n) => `${n} ${given.servedBefore[n]}`).join(", ")}`;
            }, false);

        const NOTE = "Some installed packages have changed since they were installed.";
        if (UPDATES.length)
            await step(p, `THE PACKAGES PAGE BRINGS FORWARD WHAT CHANGED AT THE SAME VERSION (${UPDATES.join(", ")}), WITH NO COMMAND LINE: each row says "Update" with its button on, and under the list the page says "${NOTE}"; "Update" on each row, the page's install button, and whatever is asked after; their sites then serve other files than before, their rows say "Up to date", the line is gone, and the person is still in Home as ${PRODUCER}`, async () => {
                // (The fault: every build makes its packages at one version, and a page that compares versions only says
                // "Up to date", button off, for a package whose file changed: only the command line could bring it forward.)
                const started = Date.now();
                const before = { ...W.touched };
                const pushedBefore = pushes.length;
                await page.goto(`${HOME}/`);
                let config = await configAt("Packages");
                const did = asked.splice(0);
                const buttonOf = (row) => row.row.locator("button.rounded-sm.border");
                const said = async (frame) => {
                    const rows = {};
                    for (const n of UPDATES) {
                        let row;
                        for (const end = Date.now() + 60000; !(row = await rowOf(frame, n)) && Date.now() < end; ) await pause(300);
                        rows[n] = row ? `"${row.button}"${(await buttonOf(row).isDisabled().catch(() => true)) ? " (the button is off)" : ""}` : "no row";
                    }
                    return rows;
                };
                // (The list of what the node offers is read a moment after the rows of what is installed.)
                let rows = await said(config);
                for (const end = Date.now() + 30000; UPDATES.some((n) => rows[n] !== '"Update"') && Date.now() < end; await pause(500)) rows = await said(config);
                const wrong = UPDATES.filter((n) => rows[n] !== '"Update"');
                check(wrong.length === 0, `the Packages page does not offer an update of ${wrong.join(", ")}: it says ${UPDATES.map((n) => `${n} ${rows[n]}`).join(", ")}`);
                check(await config.getByText(NOTE).first().isVisible().catch(() => false), `the page does not say "${NOTE}"`);
                const servedBefore = await servedOf(UPDATES);
                const storeBefore = await inStore();
                const unlisted = KEEPS.filter((a) => !storeBefore[a].startsWith('"'));
                check(unlisted.length === 0, `before the update the store does not list ${unlisted.join(", ")}: ${KEEPS.map((a) => `${a} ${storeBefore[a]}`).join(", ")}`);
                const install = config.getByRole("button", { name: /^Install \d+ packages$/ });
                for (const n of UPDATES) {
                    const row = await rowOf(config, n);
                    // (A row another one's press already took in is left as it is: a second press would take it out.)
                    if ((await row.row.locator('[role="checkbox"][aria-checked="true"]').count()) === 0) await buttonOf(row).click();
                    for (const end = Date.now() + 60000; ; await pause(300)) {
                        const now = await rowOf(config, n);
                        if (now && now.button !== "Processing" && (await now.row.locator('[role="checkbox"][aria-checked="true"]').count()) > 0 && !(await install.isDisabled().catch(() => true))) break;
                        if (Date.now() > end) throw new Error(`"Update" on ${n}'s row was not taken: ${now ? `"${now.button}"` : "no row"}; the page: ${await words(config, 300)}`);
                    }
                    did.push(`${n}'s row: "Update"`);
                }
                const label = (await install.innerText()).replace(/\s+/g, " ").trim();
                check(Number(label.match(/\d+/)?.[0]) >= UPDATES.length, `the install button says "${label}" for ${UPDATES.length} updates`);
                await install.click();
                did.push(`"${label}"`);
                const screens = [];
                let last = "";
                let ended;
                for (const end = Date.now() + 600000; !ended; await pause(250)) {
                    const now = [...(await toastsOf(config)), ...(await toastsOf(page))];
                    const key = now.join(" | ");
                    if (key !== last) screens.push(`${Math.round((Date.now() - started) / 1000)}s: ${key}`), (last = key);
                    ended = now.find((t) => /Installed package|Proposed package installation|Failed installing/.test(t));
                    if (Date.now() > end) throw new Error(`the update said nothing final in 600 s; the page said: ${screens.join(" ; ")}; Config: ${await words(config, 300)}`);
                }
                await shot("page-updates-said");
                check(/Installed package/.test(ended), `Config said: "${ended}" after ${Math.round((Date.now() - started) / 1000)} s; the page said: ${screens.join(" ; ")}; the supervisor said: ${p.log.filter((l) => /Supervisor:|failed/.test(l)).slice(-8).join(" | ")}; pushes: ${pushes.slice(pushedBefore).map((x) => `${x.status} (${x.bytes} bytes) ${x.text.slice(0, 160)}`).join(" | ")}`);
                const seconds = Math.round((Date.now() - started) / 1000);
                let servedAfter = await servedOf(UPDATES);
                const moves = (n) => !SITES[n] || servedAfter[n] !== servedBefore[n];
                for (const end = Date.now() + 60000; !UPDATES.every(moves) && Date.now() < end; await pause(1000)) servedAfter = await servedOf(UPDATES);
                const unread = UPDATES.filter((n) => SITES[n] && (servedBefore[n].startsWith("status") || servedAfter[n].startsWith("status")));
                check(unread.length === 0, `what ${unread.join(", ")} serves could not be read: ${unread.map((n) => `${n} ${servedBefore[n]} -> ${servedAfter[n]}`).join(", ")}`);
                const stayed = UPDATES.filter((n) => !moves(n));
                check(stayed.length === 0, `the page's update left the site of ${stayed.join(", ")} as it was: ${stayed.map((n) => `${n} ${servedBefore[n]}`).join(", ")}`);
                // THE STORE STILL LISTS THE APPS WHOSE PACKAGES WERE BROUGHT FORWARD, by the names it had for them.
                const storeAfter = await inStore();
                const gone = KEEPS.filter((a) => storeAfter[a] !== storeBefore[a]);
                check(gone.length === 0, `after the update the store's listing changed: ${gone.map((a) => `${a} was ${storeBefore[a]}, is ${storeAfter[a]}`).join(", ")}`);
                // THE PERSON, WHO WAS SIGNED IN ALL ALONG: the tab they have open, loaded again (Home and the sign-in page were replaced under it).
                await page.goto(`${HOME}/`);
                let bar = "";
                for (const end = Date.now() + 60000; Date.now() < end; await pause(500)) {
                    bar = await words(page, 200);
                    if (bar.includes(`@${PRODUCER}`)) break;
                }
                check(bar.includes(`@${PRODUCER}`) && new URL(page.url()).host === new URL(HOME).host, `after the update Home does not show ${PRODUCER}: the tab is at ${page.url()} and says "${bar}"`);
                config = await configAt("Packages");
                asked.length = 0;
                rows = await said(config);
                for (const end = Date.now() + 60000; UPDATES.some((n) => !rows[n].startsWith('"Up to date"')) && Date.now() < end; await pause(500)) rows = await said(config);
                const behind = UPDATES.filter((n) => !rows[n].startsWith('"Up to date"'));
                check(behind.length === 0, `after the update the Packages page says ${UPDATES.map((n) => `${n} ${rows[n]}`).join(", ")}`);
                check(!(await config.getByText(NOTE).first().isVisible().catch(() => false)), `the page still says "${NOTE}"`);
                given.servedBefore = undefined;
                return `${did.join(", ")}; passkey prompts: made ${W.touched.create - before.create}, used ${W.touched.get - before.get}; ${seconds} s to the page's last word; the page said: ${screens.join(" ; ")}; transactions pushed: ${pushes.slice(pushedBefore).map((x) => `${x.status} (${x.bytes} bytes)`).join(", ")}; served before -> after: ${UPDATES.map((n) => `${n} ${servedBefore[n]} -> ${servedAfter[n]}`).join(", ")}; the rows then: ${UPDATES.map((n) => `${n} ${rows[n]}`).join(", ")}${KEEPS.length ? `; the store lists, before -> after: ${KEEPS.map((a) => `${a} ${storeBefore[a]} -> ${storeAfter[a]}`).join(", ")}` : ""}; Home loaded again says "${bar.slice(0, 80)}"`;
            });

        if (UPDATES.length && LISTED.length)
            await step(p, `AFTER THE PAGE'S UPDATE of ${UPDATES.join(", ")}: the App Store still has the cards ${LISTED.join(", ")}, and Home's account panel still shows the Wallet row with an amount`, async () => {
                // (The fault: the store's query still answers for the wallet, and Home, which draws the Wallet row only
                // while the store lists the wallet and reads its amount from the Tokens just replaced, shows no row or no amount.)
                const now = await listingNow();
                const gone = LISTED.filter((n) => !now.has[n]);
                const said = `${listingSaid(now)}; BEFORE the update: ${given.listingBefore ? listingSaid(given.listingBefore) : "(not read)"}`;
                check(gone.length === 0, `the App Store has no card for ${gone.join(", ")} after the page's update; ${said}`);
                check(/\d/.test(now.wallet), `Home's account panel shows no Wallet row with an amount after the page's update; ${said}`);
                return said;
            }, false);

        if (WITH_CLI && ALSO.length)
            await step(p, `THE COMMAND LINE AGAIN, ONE COMMAND FOR EVERY CHAIN PACKAGE THAT CHANGED: \`psibase install --reinstall Packages Config ${ALSO.join(" ")}\`: taken by the chain; the sites of ${SAME.filter((n) => ALSO.includes(n)).join(", ") || "(none named)"} then serve other files than before; and the person signed in to Home is still in Home as ${PRODUCER}`, async () => {
                // (The faults: --reinstall leaving a package of the same version as it was; a postinstall that cannot run twice;
                // a person signed out, or left on a page that no longer works, when Home and the sign-in page are replaced.)
                const before = given.servedBefore ?? (await servedAll());
                const started = Date.now();
                const r = await P(["install", ...node, "--token", token, "--package-source", NEWER, "--reinstall", "-y", "--sign", exported, "Packages", "Config", ...ALSO]);
                const seconds = Math.round((Date.now() - started) / 1000);
                check(r.code === 0, `the command was refused after ${seconds} s: ${lastWords(r.said)}`);
                const replaced = r.said.split("\n").filter((l) => /^\s*(Reinstall|Install|Upgrade|Replace)\b/i.test(l)).map((l) => l.trim());
                const after = await servedAll();
                const moved = SAME.filter((n) => SITES[n] && after[n] !== before[n]);
                const stayed = SAME.filter((n) => SITES[n] && after[n] === before[n]);
                // (Config and Packages were brought forward by the first command: theirs are expected to stay.)
                const owed = stayed.filter((n) => ALSO.includes(n));
                const unread = SAME.filter((n) => SITES[n] && (before[n].startsWith("status") || after[n].startsWith("status")));
                check(unread.length === 0, `what ${unread.join(", ")} serves could not be read: ${unread.map((n) => `${n} ${before[n]} -> ${after[n]}`).join(", ")}`);
                check(owed.length === 0, `--reinstall left the site of ${owed.join(", ")} as it was: ${owed.map((n) => `${n} ${before[n]}`).join(", ")}`);
                // THE PERSON, WHO WAS SIGNED IN ALL ALONG: the tab they have open, loaded again.
                await page.goto(`${HOME}/`);
                let bar = "";
                for (const end = Date.now() + 60000; Date.now() < end; await pause(500)) {
                    bar = await words(page, 200);
                    if (bar.includes(`@${PRODUCER}`)) break;
                }
                check(bar.includes(`@${PRODUCER}`) && new URL(page.url()).host === new URL(HOME).host, `after the command Home does not show ${PRODUCER}: the tab is at ${page.url()} and says "${bar}"`);
                return `psibase install -a … --ca … --token <token> --package-source <dir> --reinstall -y --sign ${PRODUCER}.active.pem Packages Config ${ALSO.join(" ")}: status 0 in ${seconds} s; it said: ${replaced.join(" | ").slice(0, 900) || lastWords(r.said)}; served before -> after: ${SAME.map((n) => `${n} ${before[n]} -> ${after[n]}`).join(", ")}; changed: ${moved.join(", ") || "none"}; Home loaded again says "${bar.slice(0, 80)}"`;
            }, false);

        if (WITH_CLI) await step(p, "the exported key file is deleted", async () => {
            fs.rmSync(exported);
            check(!fs.existsSync(exported), "the key file is still there");
            return `${exported} is gone`;
        });
        await page.goto(`${HOME}/`);
    }

    for (const name of wanted) {
        if (name.startsWith("list:")) {
            // (While the walk is held: whether the Packages page shows a row, as the page stands and after a reload.)
            const row = name.slice(5);
            const config = await configAt("Packages");
            await pause(3000);
            const asIs = (await rowOf(config, row)) !== null;
            await page.reload();
            const again = await configAt("Packages");
            await pause(5000);
            const reloaded = await rowOf(again, row);
            console.log(`LIST ${row}: as the page stood: ${asIs ? "shown" : "not shown"}; after a reload: ${reloaded ? `shown, ${reloaded.version}, "${reloaded.button}"` : "not shown"}`);
            continue;
        }
        const app = APPS[name] ?? { account: name.toLowerCase(), held: true };
        const found = { presses: [], screens: [] };
        const before = { ...W.touched };
        const pushedBefore = pushes.length;
        const started = Date.now();
        const press = (label) => found.presses.push(label);

        await step(p, `${name}: AS ${PRODUCER} IN HOME, Config's Packages page offers ${name} from the node's own package directory; "Install" on its row, then the page's install button, and whatever is asked after; the install is DONE as the page says it`, async () => {
            const frame = await configAt("Packages");
            found.presses.push(...asked.splice(0));
            press('Config: "Packages"');
            let row;
            for (const end = Date.now() + 60000; !(row = await rowOf(frame, name)); ) {
                if (Date.now() > end) throw new Error(`the Packages page has no row for ${name}; it says: ${await words(frame)}`);
                await pause(300);
            }
            found.offered = row.version;
            if (given.held && row.button === "Up to date") return "(held chain: installed in an earlier round)";
            check(row.button === "Install", `${name}'s row says "${row.button}" (${row.version}) before anything was installed`);
            found.offered = row.version;
            await row.row.locator("button.rounded-sm.border").click();
            press(`${name}'s row: "Install"`);
            const install = frame.getByRole("button", { name: /^Install \d+ packages$/ });
            for (const end = Date.now() + 30000; await install.isDisabled().catch(() => true); ) {
                if (Date.now() > end) throw new Error(`the install button stayed off: ${await words(frame)}`);
                await pause(300);
            }
            const label = (await install.innerText()).replace(/\s+/g, " ").trim();
            await install.click();
            press(`"${label}"`);
            // WHATEVER THE PAGES SAY UNTIL THE INSTALL'S LAST WORD: each new toast, each new window, kept.
            let last = "";
            let ended;
            for (const end = Date.now() + 300000; !ended; ) {
                const now = [...(await toastsOf(frame)), ...(await toastsOf(page))];
                const key = `${now.join(" | ")} [${p.context.pages().length} windows]`;
                if (key !== last) found.screens.push(`${Math.round((Date.now() - started) / 1000)}s: ${key}`), (last = key);
                ended = now.find((t) => /Installed package|Proposed package installation|Failed installing/.test(t));
                if (Date.now() > end) throw new Error(`the install said nothing final in 300 s; the page said: ${found.screens.join(" ; ")}; Config: ${await words(frame, 300)}`);
                await pause(250);
            }
            found.said = ended;
            await shot(`install-${name}-said`);
            check(!/Failed installing/.test(ended), `Config said: "${ended}" after ${Math.round((Date.now() - started) / 1000)} s; passkey prompts: made ${W.touched.create - before.create}, used ${W.touched.get - before.get}; the supervisor said: ${p.log.filter((l) => /Supervisor:|failed/.test(l)).slice(-8).join(" | ")}; pushes: ${pushes.slice(pushedBefore).map((x) => `${x.status} (${x.bytes} bytes) ${x.text.slice(0, 160)}`).join(" | ")}`);
            if (/Proposed/.test(ended)) {
                // PROPOSED, NOT DONE: the Pending transactions page, the proposal, and its buttons, pressed as offered.
                const pending = await configAt("Pending transactions");
                press('Config: "Pending transactions"');
                await pause(2500);
                found.screens.push(`pending: ${await words(pending, 400)}`);
                const open = pending.locator("main button, main a").filter({ hasText: /View|Open|Details/ }).first();
                if (await open.isVisible().catch(() => false)) {
                    press(`"${(await open.innerText()).trim()}"`);
                    await open.click();
                    await pause(2500);
                    found.screens.push(`the proposal: ${await words(pending, 500)}`);
                }
                for (const act of ["Accept", "Execute"]) {
                    const button = pending.getByRole("button", { name: act, exact: true }).first();
                    if ((await button.isVisible().catch(() => false)) && !(await button.isDisabled().catch(() => true))) {
                        await button.click();
                        press(`"${act}"`);
                        await pause(6000);
                        found.screens.push(`after "${act}": ${(await toastsOf(pending)).join(" | ")} ; ${await words(pending, 300)}`);
                    }
                }
            }
            const prompts = { create: W.touched.create - before.create, get: W.touched.get - before.get };
            found.prompts = prompts;
            found.seconds = Math.round((Date.now() - started) / 1000);
            return `presses: ${found.presses.join(", ")}; passkey prompts: made ${prompts.create}, used ${prompts.get}; ${found.seconds} s; the page said: ${found.screens.join(" ; ")}; transactions pushed: ${pushes.slice(pushedBefore).map((x) => `${x.status} (${x.bytes} bytes)`).join(", ")}`;
        }, false);

        await step(p, `${name}: WHAT A PERSON THEN HAS: the account ${app.account} answers as a service; https://${app.account}.${root}/ serves ${name}'s page; it opens in Home's dock; and Config's Packages page shows ${name} "Up to date" with its version${app.held ? "" : " (REPORTED ONLY: nothing is held for this app)"}`, async () => {
            // (The fault this walk is for: an app installed through Config with code and no page, because the chunks of
            // a site kept in Files were never uploaded.)
            const faults = [];
            const hold = (ok, what) => void (ok || faults.push(what));
            // (This node asks visitors to sign in: the app's own address is asked as the person, from the app's own page,
            // which is also where the page is seen: in the dock, or in a tab of its own where the dock does not frame it.)
            const did = [];
            const { shown: frame, docked: inDock } = await arrive(app.account, async (it) => (await words(it, 200)).length > 20, did).catch((e) => (faults.push(e.message.slice(0, 400)), {}));
            const docked = frame ? await words(frame, 200) : "";
            found.docked = inDock === true;
            const fetched = async (target) => (frame ? frame.evaluate(async (t) => { const r = await fetch(t, { credentials: "include" }); return { status: r.status, text: (await r.text()).slice(0, 4000), length: Number(r.headers.get("content-length") ?? 0) }; }, target).catch((e) => ({ status: 0, text: String(e.message) })) : { status: 0, text: "the dock has no frame of the app" });
            // (A service with no query at all, Teams': its one answer is its site, held by the page below.)
            const asks = app.asks === undefined ? "/graphql" : app.asks;
            const service = asks ? await fetched(asks) : { status: "has no query (its site is its one answer)", text: "" };
            const site = await fetched("/");
            if (asks) hold(service.status === 200, `GET ${app.account}${asks}, asked from the app's page, answered ${service.status}: ${service.text.replace(/\s+/g, " ").slice(0, 160)}`);
            hold(site.status === 200 && /<html|<!doctype/i.test(site.text), `GET https://${app.account}.${root}/ answered ${site.status}: ${site.text.replace(/\s+/g, " ").slice(0, 200)}`);
            hold(docked.length > 20 && !/not found|404|no such/i.test(docked), `${name}'s page shows: "${docked}"`);
            // IN THE DOCK: held for an app whose package lists itself in the App Store (the dock frames what the store
            // lists); for the others, where it was shown is said.
            if (app.store) hold(inDock === true, `${HOME}/@${app.account}/ did not show ${name} in the dock: ${did.join(", ")}`);
            await shot(`install-${name}-shown`);
            const config = await configAt("Packages");
            asked.length = 0;
            let row;
            for (const end = Date.now() + 30000; Date.now() < end; ) {
                row = await rowOf(config, name);
                if (row?.button === "Up to date") break;
                await pause(500);
            }
            hold(row?.button === "Up to date" && row.version === found.offered, `Config's row for ${name} says "${row?.button}" with "${row?.version}" (offered: ${found.offered})`);
            let store = "";
            if (app.store !== undefined || true) {
                // (The App Store, as the producer sees it: whether the app is listed. Recorded.)
                await page.goto(`${HOME}/@appstore/`);
                for (const end = Date.now() + 30000; Date.now() < end; ) {
                    const s = frameOf(page, "appstore");
                    store = s ? await words(s, 1500) : "";
                    if (store.length > 40) break;
                    await pause(500);
                }
                await pause(3000);
                const s = frameOf(page, "appstore");
                store = s ? await words(s, 3000) : "";
                found.store = new RegExp(`\\b${name}\\b`).test(store);
            }
            const said = `service ${service.status}; page ${site.status} (${site.text.length} bytes); ${inDock ? "shown IN THE DOCK" : `shown OUTSIDE the dock (${did.join(", ")})`}: "${docked.slice(0, 80)}"; Config: "${row?.button}" ${row?.version}; the App Store ${found.store ? "lists" : "does NOT list"} ${name}`;
            if (!app.held) return `REPORTED ONLY: ${said}${faults.length ? `; NOT AS WANTED: ${faults.join(" ;; ")}` : ""}`;
            check(faults.length === 0, `${faults.join(" ;; ")} [${said}]; the node's log: ${path.join(chainDir, "node.log")}`);
            return said;
        }, false);

        if (app.first)
            await step(p, `${name}: ITS FIRST SCREEN, IN HOME'S DOCK, answered as a person answers it: whatever ${name} asks first is given the plainest answer, another app's question on top is allowed, and ${name} is then up in the dock and usable`, async () => {
                // (The faults: an app whose first screen cannot be got past by its own buttons; one that leaves the dock
                // or loses the person's account on its first press.)
                const did = [];
                const before = { ...W.touched };
                const pushedBefore = pushes.length;
                const started = Date.now();
                const { shown, docked } = await arrive(app.account, async (it) => (await words(it, 200)).length > 20, did);
                check(docked, `${name} is not shown in the dock (${new URL(shown.url()).host}): ${did.join(", ")}`);
                const said = await FIRST[app.first](shown, did);
                check(frameOf(page, app.account) === shown && new URL(page.url()).host === new URL(HOME).host && new URL(page.url()).pathname.startsWith(`/@${app.account}`), `after its first screen ${name} is not the app in Home's dock: the tab is at ${page.url()}`);
                await shot(`install-${name}-first`);
                found.first = { presses: did.length, prompts: { create: W.touched.create - before.create, get: W.touched.get - before.get }, seconds: Math.round((Date.now() - started) / 1000) };
                return `${said}; presses and answers: ${did.join(", ") || "none"}; passkey prompts: made ${found.first.prompts.create}, used ${found.first.prompts.get}; ${found.first.seconds} s; transactions pushed: ${pushes.slice(pushedBefore).map((x) => `${x.status} (${x.bytes} bytes)`).join(", ") || "none"}`;
            }, false);
    }

    if (process.env.SIGN_OUT_IN === "1" && !given.held)
        await step(p, `AT THE END, ${PRODUCER} presses Home's "Sign out", and signs in again with the passkey: IN HOME AS ${PRODUCER}`, async () => {
            // (The fault, in WebKit: the sign-in ended in Home as nobody. As Home's production-walk-person.mjs walks it.)
            const as = () => page.evaluate(() => (window.__home ? window.__home.account : undefined)).catch(() => undefined);
            const atHome = () => new URL(page.url()).host === new URL(HOME).host;
            await page.goto(`${HOME}/`);
            for (const end = Date.now() + 60000; (await as()) !== PRODUCER; await pause(300)) check(Date.now() < end, `before the sign-out Home does not act as ${PRODUCER}: "${await words(page, 200)}"`);
            await page.click("#me");
            await page.waitForSelector("#panel-me.open", { timeout: T });
            const out = page.locator('#panel-me.open [data-do="sign-out"]:visible').first();
            const outLabel = (await out.innerText()).replace(/\s+/g, " ").trim();
            await out.click({ timeout: T });
            const did = [`pressed "${outLabel}"`];
            for (const end = Date.now() + 60000; !(atHome() && (await as()) === null); await pause(300)) {
                if (Date.now() > end) throw new Error(`signing out did not end in Home as nobody: the tab is at ${page.url().slice(0, 120)} and says "${await words(page, 200)}"`);
                if (await page.locator("#leave-go").isVisible().catch(() => false)) (await page.click("#leave-go").catch(() => {})), did.push("pressed the leave screen's button");
            }
            const outSaid = await words(page, 120);
            const before = { ...W.touched };
            const inButton = page.locator('#welcome [data-do="sign-in"]:visible').first();
            const inLabel = (await inButton.innerText()).replace(/\s+/g, " ").trim();
            await inButton.click({ timeout: T });
            did.push(`pressed "${inLabel}"`);
            let typed = false, logged = 0, lastAt = "";
            const started = Date.now();
            for (const end = Date.now() + 90000; !(atHome() && (await as()) === PRODUCER); await pause(300)) {
                const host = new URL(page.url()).host;
                if (host !== lastAt) lastAt = host;
                if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${PRODUCER} (did: ${did.join(", ")}): the tab is at ${page.url().slice(0, 140)}, Home acts as ${JSON.stringify(await as())}, passkey prompts used ${W.touched.get - before.get}; the page says "${await words(page, 300)}"`);
                const go = page.locator("button.si-btn", { hasText: `Log in as ${PRODUCER}` }).first();
                if (logged < 2 && (await go.isVisible().catch(() => false))) {
                    await go.click().catch(() => {});
                    logged++;
                    did.push(`pressed "Log in as ${PRODUCER}"`);
                    await pause(600);
                } else if (!typed && (await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
                    await page.fill("#start-name", PRODUCER);
                    const label = (await page.locator("#btn-create").innerText().catch(() => "")).replace(/\s+/g, " ").trim();
                    await page.click("#btn-create");
                    typed = true;
                    did.push(`typed ${PRODUCER}`, `pressed "${label}"`);
                } else if (host.startsWith("vault.") && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                    const label = (await page.locator("#act").innerText().catch(() => "")).trim();
                    await page.click("#act").catch(() => {});
                    did.push(`the Vault's page: pressed "${label}"`);
                    await pause(500);
                }
            }
            // (Held a moment longer: a Home that shows the account and then drops it.)
            await pause(3000);
            check(atHome() && (await as()) === PRODUCER, `Home acted as ${PRODUCER} and 3 s later acts as ${JSON.stringify(await as())} at ${page.url().slice(0, 120)}`);
            check(W.touched.get - before.get >= 1, `signed in again and the passkey was not presented (did: ${did.join(", ")})`);
            const bar = await words(page, 160);
            check(bar.includes(`@${PRODUCER}`), `Home's window does not show @${PRODUCER}: "${bar}"`);
            return `${did.join(", ")}; signed out Home said: "${outSaid}"; passkey prompts: made ${W.touched.create - before.create}, used ${W.touched.get - before.get}; ${Math.round((Date.now() - started) / 1000)} s from "${inLabel}" to Home as ${PRODUCER}; Home says: "${bar.slice(0, 100)}"`;
        }, false);
};

if (!globalThis.walkHeld) await import("./production-handover.mjs");
