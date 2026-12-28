// THE WAY THROUGH A SIGN-UP AND A SIGN-IN, as a visitor takes it, for the
// browser scripts of this directory: the device's virtual passkeys, the
// vault's window, and the walk from the sign-in page's button to an app.
// (gofractally/psibase#2532: every new account enters by an invite. The
// sign-up service's first page, its provider, the invite's own page where
// the name is chosen, the vault's window where the passkey is made, Home.)
//
// Nothing here starts a browser or reads the command line: signin-lib.mjs
// does, and gives these with its own visitor and steps; a script that has a
// browser and a step runner of its own (client-host.mjs) takes them from
// here. A visitor `p` is { context, page, cdp, authenticatorId, log,
// visited, hasPrf }.

export const S = "https";
export const T = 30000;
export const visible = (page, sel) => page.locator(sel).first().isVisible().catch(() => false);
/** The sign-up service's first page: its first way. And the form of the invite's page, where the name is chosen. */
export const HOW = "#providers button >> nth=0";
export const NAME_FORM = "main form";

/** The word a walk keeps in the place of a handle (`noHandle`). */
export const HANDLE_NOT_KEPT = "not-kept";
/**
 * AN ADDRESS AS A WALK KEEPS OR PRINTS IT: THE HANDLE OF WHAT A PASSKEY UNLOCKED IS LEFT OUT. The sign-in page hands
 * the vault's own page that handle in its address (the `pk` mark of the address's query), and a walk can write one
 * there too. What a walk records of a tab's addresses and of a window's requests, and what it prints of an address
 * where a step fails, has a fixed word in the place of that mark's value. Everything else of the address is as it
 * was: the other marks (those whose names only begin so, `pk_error`, `pk_message`, `pk_state`, among them) and all
 * that follows `#`. Text that has no such mark, or is no address, is given back as it is.
 * (Held by Supervisor ui src/walk-keeps-no-handle.test.ts.)
 */
export const noHandle = (address) => {
    const text = String(address);
    const hash = text.indexOf("#");
    const upTo = hash < 0 ? text.length : hash;
    return text.slice(0, upTo).replace(/([?&]pk=)[^&]*/g, `$1${HANDLE_NOT_KEPT}`) + text.slice(upTo);
};

/** Every host a passkey was asked for on, by anyone, in the whole run. */
export const promptedAt = [];
/**
 * What a page of a visitor is given: this script's ears on it, and the device's passkeys (a virtual authenticator
 * is one page's). `from`: another page of the same visitor, whose passkeys this one is to have too.
 */
export const equip = async (p, page, hasPrf, from) => {
    page.on("console", (m) => {
        const at = /^PASSKEY_PROMPT .* at=(\S+)/.exec(m.text());
        if (at) promptedAt.push(at[1]);
        p.log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`);
    });
    page.on("pageerror", (e) => p.log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) p.log.push(`[http ${r.status()}] ${r.request().method()} ${noHandle(r.url()).slice(0, 150)}`);
    });
    // (THE TAB'S ROAD, each address without the handle of what a passkey unlocked: `noHandle`.)
    page.on("framenavigated", (f) => f === page.mainFrame() && p.visited.push(noHandle(f.url())));
    const cdp = await p.context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: {
            protocol: "ctap2",
            ctap2Version: "ctap2_1",
            transport: "internal",
            hasResidentKey: true,
            hasUserVerification: true,
            isUserVerified: true,
            hasPrf,
            hasLargeBlob: true,
            automaticPresenceSimulation: true,
        },
    });
    if (from)
        for (const credential of (await from.cdp.send("WebAuthn.getCredentials", { authenticatorId: from.authenticatorId })).credentials)
            await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
    return { cdp, authenticatorId };
};


/**
 * Carries a sign-up or sign-in on from the first screen's button to the
 * app, doing what a visitor would at each screen, each thing once. Returns
 * what it did.
 *
 * `switching`: the supervisor's switching page, which asks before an app is
 * switched to another of its accounts, is answered too (one press).
 *
 * `atHome`: a sign-up lands in Home, and the visitor then goes on to where
 * they were going. What the caller wants seen or waited for IN HOME, in that
 * window, before it goes on, is done here (awaited; what it throws ends the
 * way). Most callers want nothing.
 */
export const carryOn = async (p, name, { password, host, switching = false, atHome } = {}) => {
    if (!host) throw new Error("carryOn: which host is the visitor on their way to?");
    // (The network's name, with its port: what follows the app's name in the host.)
    const root = host.slice(host.indexOf(".") + 1);
    // (The page the visitor is on: it becomes the vault's window when a sign-up's passkey is made there.)
    let page = p.page;
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${did.join(", ") || "nothing"}`);
        const at = new URL(page.url());
        // (The app's host also serves the entering page, which a visitor passes on the way in and
        // out: gofractally/psibase#2380. That is not the app.)
        const arrived = (u) => u.host === host && !u.pathname.startsWith("/common/enter");
        if (arrived(at) && !(await visible(page, "#signin"))) {
            await page.waitForTimeout(400);
            if (arrived(new URL(page.url()))) return did;
        }
        if (await visible(page, "#fb-keep:not([hidden]) #fb-kept")) {
            // A passkey that gives no secret: its password, shown once.
            await once("keep-password", async () => {
                p.password = await page.inputValue("#fb-key");
                p.keepForm = {
                    name: await page.inputValue("#fb-keep-name"),
                    readOnly: await page.locator("#fb-keep-name").evaluate((el) => el.readOnly),
                    autocomplete: await page.getAttribute("#fb-key", "autocomplete"),
                };
                await page.click("#fb-kept");
            });
        } else if (await visible(page, "#fb-ask:not([hidden]) #fb-input")) {
            await once("enter-password", async () => {
                p.askForm = { name: await page.inputValue("#fb-name") };
                await page.fill("#fb-input", password ?? p.password ?? "");
                await page.click('#fb-form button[type="submit"]');
            });
        } else if (await visible(page, "#acct-name-form:not([hidden]) #acct-create")) {
            // Back from the provider: the username, proposed from the
            // provider's handle, and the button that makes its passkey.
            await once("name", async () => {
                p.nameForm = { proposed: await page.inputValue("#acct-name") };
                if (p.nameForm.proposed !== name) await page.fill("#acct-name", name);
                await page.waitForSelector("#acct-create:not([disabled])", { timeout: T });
                p.nameForm.button = (await page.locator("#acct-create").innerText()).trim();
                await page.click("#acct-create");
            });
        } else if (new URL(page.url()).host.startsWith("x-signup.") && (await visible(page, "#providers button"))) {
            // The sign-up service's own first page: the ways it offers (gofractally/psibase#2390).
            await once("how", async () => {
                p.how = { said: (await page.locator("#lede").innerText()).trim(), ways: await page.locator("#providers button").allInnerTexts() };
                await page.click("#providers button >> nth=0");
            });
        } else if (new URL(page.url()).host.startsWith("invite.") && (await visible(page, "form #handle:not([disabled])"))) {
            // EVERY NEW ACCOUNT ENTERS BY AN INVITE (gofractally/psibase#2532): the sign-up service made one, and
            // this is its own page. The name, and the button that opens the vault's window for the passkey. THE
            // VISITOR GOES ON IN THAT WINDOW (it ends in Home, signed in), so it is their page from here on; the
            // invite's page, which says the account is made, is closed.
            await once("name", async () => {
                p.nameForm = { proposed: await page.inputValue("#handle"), said: (await page.locator("h1").innerText()).trim() };
                await page.fill("#handle", name);
                await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
                p.nameForm.button = (await page.locator('form button[type="submit"]').innerText()).trim();
                const invitePage = page;
                const { vault } = await openVault(p, page);
                p.page = page = vault;
                p.invitePage = invitePage;
            });
        } else if (new URL(page.url()).host.startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
            // (A passkey asked for before this window had the device, or without a press: the page offers the press.)
            await page.click("#act").catch(() => {});
        } else if (p.invitePage && new URL(page.url()).host === `home.${root}` && !new URL(page.url()).pathname.startsWith("/common/enter") && host !== `home.${root}`) {
            // A sign-up lands in Home. The visitor then goes where they were going, as the account they now are.
            await once("to-app", async () => {
                await p.invitePage.close().catch(() => {});
                await atHome?.(page);
                await page.goto(`${S}://${host}/`);
            });
        } else if (did.includes("to-app") && new URL(page.url()).host.startsWith("supervisor.") && (await visible(page, `text=Continue as ${name}`))) {
            // An app that is not the network's own asks which account it is to see (the sign-in page's account step):
            // the new account is on this device, and the visitor says so. (The wallet and Home ask nothing.)
            await once("continue", () => page.click(`text=Continue as ${name}`));
        } else if (switching && new URL(page.url()).pathname === "/switch.html" && (await visible(page, "#ask-switch:not([disabled])"))) {
            // The supervisor's switching page asks before an app is switched to another of its accounts (gofractally/psibase#2390).
            await once("switch", () => page.click("#ask-switch"));
        } else if (await visible(page, "#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", p.handle ?? name);
                await page.click("#approve");
            });
        }
        await page.waitForTimeout(300);
    }
};
/**
 * On the invite's page, with a name that is free typed in: "Create passkey". Gives the vault's window, which that
 * press opens and where the passkey is made.
 *
 * THE DEVICE IS THAT WINDOW'S FROM HERE. A virtual authenticator is one page's, so the new window is given one with
 * the passkeys the visitor had; `p.cdp` and `p.authenticatorId` are then the window's. A PASSKEY COPIED TO ANOTHER
 * PAGE NO LONGER GIVES ITS SECRET (Chromium keeps that apart from what it lets a script copy): an account's passkey
 * opens the account only in the window it was made in. A script that logs in with a passkey later does it in that
 * window (after a sign-up through carryOn, `p.page`), and not after a further sign-up on the same device.
 *
 * `release()`: the device the visitor had before, for a window that closed having made no passkey.
 */
export const openVault = async (p, page = p.page) => {
    const [vault] = await Promise.all([p.context.waitForEvent("page", { timeout: T }), page.click(`${NAME_FORM} button[type="submit"]`)]);
    const had = { cdp: p.cdp, authenticatorId: p.authenticatorId };
    try {
        Object.assign(p, await equip(p, vault, p.hasPrf ?? true, had));
    } catch (e) {
        // (The window had gone already: the invite's page said the sign-up could not go on.)
        if (!vault.isClosed()) throw e;
    }
    return { vault, release: () => Object.assign(p, had) };
};
