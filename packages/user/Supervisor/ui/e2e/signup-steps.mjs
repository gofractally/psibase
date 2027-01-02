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
//
// `carryOn` HAS A CHECK OF ITS OWN, carry-on.selftest.mjs: the function is
// run in a headless browser over stand-in pages (no chain, and nothing
// that listens), and held to pressing a screen's button once, and to the
// one line it writes where it ends well.
//   PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> node carry-on.selftest.mjs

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
 * THE VAULT PAGE'S MAIN BUTTON (#act), PRESSED AS A PERSON PRESSES IT: ONCE FOR A SCREEN (gofractally/psibase#3202).
 *
 * A SCREEN: the vault's page at an address (its host and path), under a heading (#title), with words on its button.
 * The address's query is no part of it: that differs each time round a circle (the handle of what the passkey gave).
 *
 * A SHOWING of a screen: from when the page puts the button up until it takes it away (the vault's pages hide it:
 * `hidden`), puts another heading or other words there, or the document is left. A button that is still up after
 * its press, while the page does what the press asked, is THE SAME SHOWING, however long that takes and whether or
 * not the page writes the same words again meanwhile (the vault's own page does, after a press): it is not pressed
 * again. A button that was taken away and is up again, or is met in another document, is ANOTHER SHOWING, however
 * fast it came. That is counted where it happens, on the button itself, by an observer put there at the first look:
 * a showing that went and came between two looks is not missed, and a look that failed decides nothing.
 *
 * THE RULE: the first showing of a screen is pressed, once. A LATER SHOWING OF A SCREEN THAT WAS PRESSED IS NOT
 * PRESSED: its press led back to it, and `look` throws, naming the screen, its words and how often it came. (The
 * vault's "Not a key this passkey makes", whose button "Use another passkey" leads to the passkey and back to
 * itself where the device has one passkey: pressed 268 times in 90 s before this.) A press that could not be made
 * (the button was not active, or went) is no press: it is made at a later look.
 *
 * NO SCREEN IS ALLOWED TWICE. On the roads the walks are carried along by this (a sign-up in the vault's window, a
 * log-in by the passkey page, the vault's question on the way into an app, a vault that is opened) each of the
 * vault's screens is come to once. The page's own "Try again" is pressed once like any other, and a second one ends
 * the carrying with its words. ONE SCREEN OF THE VAULT DOES ASK FOR ITS PRESS TWICE, BY DESIGN: "Destroy keys",
 * which says "Press the button again" when the visitor is back from the passkey. No walk is carried through it by
 * this; one that is to be needs that screen allowed here, by what its page says, and not a count for every screen.
 *
 * `press`: how the button is pressed, given the button; what it throws is a press that could not be made. `carryOn`
 * gives none (a click). A step that holds more of a press (person-by-key.mjs: the button drawn inside the window)
 * gives its own, and keeps this one rule.
 */
export const vaultButton = (press = (act) => act.click({ timeout: 5000 })) => {
    const screens = new Map();
    /** Each press, in order: `{ at, heading, button }`. */
    const pressed = [];
    /** The showing looked at last, in this carrying: which, of which screen, and whether it was pressed. */
    let up;
    /** One look, and the press if it is due. Gives the screen that is up and whether this showing of it was pressed; nothing where no button is up. */
    const look = async (page) => {
        // ONE BUTTON OF ONE DOCUMENT, from the look to the press: where the page was left meanwhile both end there.
        const act = await page.$("#act").catch(() => null);
        if (!act) return undefined;
        try {
            const seen = await act
                .evaluate((act) => {
                    if (act.hidden) return null;
                    const said = (el) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
                    const screen = [`${location.host}${location.pathname}`, said(document.getElementById("title")), said(act)];
                    // (Kept on the button: it is this button's, in this document, for as long as either is there.)
                    let known = act.__carryOn;
                    if (!known) {
                        known = act.__carryOn = { id: Math.random().toString(36).slice(2), away: 0, at: -1, words: "", shown: 0 };
                        // (Taken away: `hidden` put on a button that did not have it.)
                        known.count = (records) => {
                            for (const record of records) if (record.oldValue === null) known.away++;
                        };
                        known.watch = new MutationObserver(known.count);
                        known.watch.observe(act, { attributes: true, attributeFilter: ["hidden"], attributeOldValue: true });
                    }
                    known.count(known.watch.takeRecords());
                    const words = screen.join("\n");
                    if (known.at !== known.away || known.words !== words) Object.assign(known, { at: known.away, words, shown: known.shown + 1 });
                    return { showing: `${known.id}#${known.shown}`, at: screen[0], heading: screen[1], button: screen[2] };
                })
                .catch(() => undefined);
            // (Between two pages, or the button went as it was looked at.)
            if (!seen) return undefined;
            // (Told from the last one HERE: a showing whose look was lost on its way back is still new at the next, and
            // what a carrying before this one looked at is new to this one.)
            if (seen.showing !== up?.showing) {
                const key = [seen.at, seen.heading, seen.button].join("\n");
                const screen = screens.get(key) ?? { at: seen.at, heading: seen.heading, button: seen.button, came: 0, pressed: 0 };
                screens.set(key, screen);
                screen.came++;
                up = { showing: seen.showing, screen, pressed: false };
                if (screen.pressed)
                    throw Object.assign(
                        new Error(
                            `the vault's page came back to a screen whose button was pressed already: "${screen.heading}", with the button "${screen.button}" (${screen.at}). It has come ${screen.came} times and was pressed once; the press led back to it, and it is not pressed again`,
                        ),
                        { screen: { ...screen } },
                    );
            }
            if (!up.pressed && (await Promise.resolve().then(() => press(act)).then(() => true, () => false))) {
                up.pressed = true;
                up.screen.pressed++;
                pressed.push({ at: up.screen.at, heading: up.screen.heading, button: up.screen.button });
            }
            return { ...up.screen, pressed: up.pressed };
        } finally {
            await act.dispose().catch(() => {});
        }
    };
    return { look, pressed };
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
 *
 * THE VAULT PAGE'S MAIN BUTTON IS PRESSED ONCE FOR A SCREEN, AND A SCREEN THAT COMES BACK AFTER ITS PRESS ENDS THE
 * CARRYING (`vaultButton`, above): this throws, naming the screen.
 *
 * WHAT WAS PRESSED THERE IS GIVEN BACK WITH WHAT WAS DONE, as `did.pressed`: one `{ at, heading, button }` for each
 * press of the vault page's button, in order (`did.pressed.length`: how many). `did` itself is as it always was,
 * the names of the things done once and nothing of that button: walks count it and compare it. What this throws
 * carries both (`error.did`, `error.pressed`; and `error.screen`, where a screen came back).
 *
 * A CARRYING THAT ENDS WELL WRITES ONE LINE on standard output, a detail line of the walk, in the words of what it
 * throws: `     carried on and came to <the app's name>: did: ...; pressed on the vault's page: "<button>" under
 * "<heading>", ...`; a carrying that throws writes none, and nothing is written when this file is loaded.
 *
 * `limit`: how long it carries on before it gives up, in milliseconds.
 */
export const carryOn = async (p, name, { password, host, switching = false, atHome, limit = 90000 } = {}) => {
    if (!host) throw new Error("carryOn: which host is the visitor on their way to?");
    // (The network's name, with its port: what follows the app's name in the host.)
    const root = host.slice(host.indexOf(".") + 1);
    // (The page the visitor is on: it becomes the vault's window when a sign-up's passkey is made there.)
    let page = p.page;
    const did = [];
    const vault = vaultButton();
    // (Beside the names, not among them: `did.length`, `did.join()` and what is written of `did` are as they were.)
    Object.defineProperty(did, "pressed", { value: vault.pressed });
    const said = () => `did: ${did.join(", ") || "nothing"}; pressed on the vault's page: ${vault.pressed.map((one) => `"${one.button}" under "${one.heading}"`).join(", ") || "nothing"}`;
    const ended = (why, more) => Object.assign(new Error(`${why}; ${said()}`), { did, pressed: vault.pressed, ...more });
    /** The vault's screen that is up, as of the look before this one. */
    let standing;
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + limit;
    for (;;) {
        if (Date.now() > end)
            throw ended(
                `did not reach ${host}${standing ? `: the vault's page still shows "${standing.heading}", with the button "${standing.button}" (${standing.at}), which ${standing.pressed ? "was pressed once and is not pressed again" : "could not be pressed"}` : ""}`,
            );
        standing = undefined;
        const at = new URL(page.url());
        // (The app's host also serves the entering page, which a visitor passes on the way in and
        // out: gofractally/psibase#2380. That is not the app.)
        const arrived = (u) => u.host === host && !u.pathname.startsWith("/common/enter");
        if (arrived(at) && !(await visible(page, "#signin"))) {
            await page.waitForTimeout(400);
            if (arrived(new URL(page.url()))) {
                // (A detail line of the walk, five spaces in. The app by its name alone: its host up to the first dot.)
                console.log(`     carried on and came to ${host.split(".")[0]}: ${said()}`);
                return did;
            }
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
            // ONCE FOR A SCREEN: `vaultButton`.
            standing = await vault.look(page).catch((error) => {
                throw ended(`did not reach ${host}: ${error.message}`, { screen: error.screen });
            });
        } else if (p.invitePage && new URL(page.url()).host === `home.${root}` && !new URL(page.url()).pathname.startsWith("/common/enter") && host !== `home.${root}`) {
            // A sign-up lands in Home. The visitor then goes where they were going, as the account they now are.
            await once("to-app", async () => {
                await p.invitePage.close().catch(() => {});
                await atHome?.(page);
                await page.goto(`${S}://${host}/`);
            });
        } else if (did.includes("to-app") && new URL(page.url()).host.startsWith("supervisor.") && (await visible(page, `text=Continue as ${name}`))) {
            // An app asks which account it is to see (the sign-in page's account step): the new account is on this
            // device, and the visitor says so. (Home, the dock, asks nothing; every other app asks.)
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
