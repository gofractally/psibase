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
    const NEWER = process.env.UPGRADE_WITH_CLI;
    if (NEWER && !given.held) {
        const fs = await import("node:fs");
        const { execFile } = await import("node:child_process");
        const { handOff } = given;
        const exported = path.join(chainDir, `${PRODUCER}.active.pem`);
        const node = ["-a", `https://${host}:${handOff.network.httpsPort}/`, "--ca", handOff.network.caCert];
        const P = (args) => new Promise((resolve) => execFile(handOff.tools.psibase, args, { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), said: `${out}${err}` })));
        const lastWords = (said) => said.split("\n").map((l) => l.trim()).filter(Boolean).slice(-4).join(" | ").slice(0, 700);
        const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
        outsideOk = true;

        await step(p, `ON A CHAIN WITH THE CONFIG OF BEFORE: Config (outside the dock), Packages, ${wanted[0]}'s "Install", the install button: the page says "Failed installing" and nothing is installed`, async () => {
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

        await step(p, `AS ${PRODUCER}, AT THE KEYS SCREEN: "Export signing key", the passkey touched at the Vault's page, and the key file the page gives is SAVED (a key is on disk from here to the end of the upgrade)`, async () => {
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

        await step(p, "THE COMMAND LINE, signing with that file: `psibase login`, then `psibase install --reinstall Packages Config` from the newer packages: taken by the chain", async () => {
            // (The faults: a key file the tool does not take; the exported key not an authority for the network's packages.)
            const login = await P(["login", ...node, "--sign", exported, PRODUCER]);
            check(login.code === 0, `psibase login was refused: ${lastWords(login.said)}`);
            const token = login.out.trim().split("\n").filter(Boolean).pop() ?? "";
            check(token.length > 20, `psibase login printed no token: ${lastWords(login.said)}`);
            const started = Date.now();
            const r = await P(["install", ...node, "--token", token, "--package-source", NEWER, "--reinstall", "-y", "--sign", exported, "Packages", "Config"]);
            check(r.code === 0, `the upgrade was refused: ${lastWords(r.said)}`);
            return `psibase login -a https://${host}:<port>/ --ca <ca.pem> --sign ${PRODUCER}.active.pem ${PRODUCER} (a token of ${token.length} characters); psibase install -a … --ca … --token <token> --package-source <dir> --reinstall -y --sign ${PRODUCER}.active.pem Packages Config: status 0 in ${Math.round((Date.now() - started) / 1000)} s; its last words: ${lastWords(r.said)}`;
        });

        await step(p, "the exported key file is deleted", async () => {
            fs.rmSync(exported);
            check(!fs.existsSync(exported), "the key file is still there");
            return `${exported} is gone`;
        });
        // (From here the chain has the Config that lists itself: the dock opens it.)
        outsideOk = process.env.CONFIG_OUTSIDE === "1";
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
};

if (!globalThis.walkHeld) await import("./production-handover.mjs");
