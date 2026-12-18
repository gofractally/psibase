// SIGNING UP AND SIGNING IN WITH THE ACCOUNT'S SECRET KEY, typed in place of a passkey, as a person does it: the
// steps, for any walk. (Vault ui/src/passkey/secret-key.ts: behind "Other options", the 128 hex characters that are
// THIS NETWORK'S root itself, what everything of the person here is made of (64 bytes, used as they are: no hash, no
// network's id; a key is of the one network it was made or shown on). A walk that uses these needs NO passkey device of any kind: no virtual
// authenticator, no stand-in for `navigator.credentials`.)
//
// Nothing here starts a browser or reads the command line. A step is given the page the person is on and presses
// what they would press, each control checked to be drawn inside the window first. The key is typed on the vault's
// own page and nowhere else: a step that finds the field anywhere else fails.
//
//   const asked = await passkeyEars(context);           every passkey request of the context's pages, from now on
//   const secret = newSecretKey();                      128 hex characters
//   page = await signUpWithSecretKey({ page, context, root, name, secret });     from the network's sign-in page
//   page = await signInWithSecretKey({ page, root, name, secret });              from the network's sign-in page
//   await logInAsWithSecretKey({ page, root, name, secret });                    from its list of accounts, by the account's own row
//   asked.prompts()                                      requests a person would have been shown: a walk holds 0
import { randomBytes } from "node:crypto";

const T = 45000;

/** A new secret key: 64 random bytes, as 128 hex characters. They are the root of whichever network they are first typed on. */
export const newSecretKey = () => randomBytes(64).toString("hex");

/**
 * EVERY PASSKEY REQUEST of every page and frame of `context`, from now on: `asked.all` in order, as
 * { op, at, top, silent }. `prompts()`: those a person would have been shown (a silent look, `uiMode: "immediate"`,
 * shows nothing where the device has no passkey).
 */
export const passkeyEars = async (context) => {
    const all = [];
    await context.exposeBinding("__walkPasskeyAsked", (_source, said) => void all.push(JSON.parse(said)));
    await context.addInitScript(() => {
        if (!navigator.credentials) return;
        const where = Object.getPrototypeOf(navigator.credentials);
        if (where.__walkEars) return;
        where.__walkEars = true;
        for (const op of ["get", "create"]) {
            const real = where[op];
            where[op] = function (options) {
                if (options && options.publicKey) {
                    let top = "(a frame)";
                    try {
                        top = window.top === window ? location.origin : (location.ancestorOrigins?.[location.ancestorOrigins.length - 1] ?? top);
                    } catch {
                        /* another origin's top: a frame */
                    }
                    window.__walkPasskeyAsked?.(JSON.stringify({ op, at: location.origin, top, silent: options.uiMode === "immediate" }));
                }
                return real.call(this, options);
            };
        }
    });
    return { all, prompts: () => all.filter((a) => !a.silent) };
};

const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
const visible = (page, selector) => page.locator(selector).first().isVisible().catch(() => false);
const words = async (page) => (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");

/** A press as this view's person makes it: a tap where the page has touch, a click with a mouse. */
const pressAs = (locator, touch) => (touch ? locator.tap({ timeout: T }) : locator.click({ timeout: T }));

/**
 * A press of what a person can see, for the controls this way of signing in adds ("Other options", the key's
 * button): the control is drawn, whole, inside the window as it stands (nothing is scrolled for them), and is at
 * least 44 px high to press.
 */
export const pressSeen = async (page, locator, what, { touch = false } = {}) => {
    await locator.waitFor({ state: "visible", timeout: T });
    const box = await locator.boundingBox();
    const size = page.viewportSize();
    if (!box || box.x < 0 || box.y < 0 || box.x + box.width > size.width + 0.5 || box.y + box.height > size.height + 0.5)
        throw new Error(`${what} is not inside the window (${size.width}x${size.height}): ${JSON.stringify(box)}`);
    if (box.height < 43.5) throw new Error(`${what} is ${box.height}px high to press: under 44`);
    await pressAs(locator, touch);
    return box;
};

/**
 * ON THE VAULT'S OWN PAGE, the screen that asks for the key: it is the top-level page of the vault's host, it has one
 * field and one primary button, the button is dead until the key is whole, and the key is typed and sent.
 * Returns what the screen said.
 */
export const typeSecretKey = async (page, root, secret, { touch = false } = {}) => {
    await page.waitForSelector("#sk-field", { state: "visible", timeout: T });
    if (hostOf(page) !== `vault.${root}` || new URL(page.url()).pathname !== "/passkey.html") throw new Error(`a secret key is asked for at ${page.url().slice(0, 120)}: it is asked for on the vault's own page only`);
    if (await page.evaluate(() => window.top !== window)) throw new Error("the page that asks for a secret key is in a frame");
    const said = { title: (await page.locator("#title").innerText()).trim(), lede: (await page.locator("#lede").innerText()).trim() };
    const drawn = await page.evaluate(() => {
        const shown = (el) => el.getClientRects().length > 0;
        const field = document.getElementById("sk-field");
        return {
            fields: [...document.querySelectorAll("input")].filter(shown).length,
            primary: [...document.querySelectorAll("button.primary")].filter(shown).map((b) => b.textContent.trim()),
            dead: document.getElementById("sk-go").disabled,
            type: field.type,
            named: field.hasAttribute("name"),
            completes: field.getAttribute("autocomplete"),
        };
    });
    if (drawn.fields !== 1 || drawn.primary.length !== 1) throw new Error(`the key's screen shows ${drawn.fields} fields and the primary buttons ${JSON.stringify(drawn.primary)}: one of each`);
    if (!drawn.dead) throw new Error("the key's button can be pressed before a key is typed");
    if (drawn.type !== "text" || drawn.named || drawn.completes !== "off") throw new Error(`the key's field is one a browser would offer to save or fill: ${JSON.stringify(drawn)}`);
    // (Typed as a person pastes it from a note: capitals, spaces and 0x. The page puts it right; nobody is told to.)
    await page.locator("#sk-field").fill(`0x ${secret.toUpperCase().match(/.{8}/g).join(" ")}`);
    const held = await page.locator("#sk-field").inputValue();
    if (held !== secret.toLowerCase()) throw new Error(`the field holds "${held.slice(0, 12)}…" (${held.length} characters) after the key was pasted with capitals, spaces and 0x`);
    await page.waitForSelector("#sk-go:not([disabled])", { timeout: T });
    await pressSeen(page, page.locator("#sk-go"), `the key's "${drawn.primary[0]}"`, { touch });
    return said;
};

/** Whether Home's dock is up in `page` as `who` (`null`: as nobody). */
export const atHomeAs = async (page, root, who) =>
    hostOf(page) === `home.${root}` && !new URL(page.url()).pathname.startsWith("/common/enter") && (await page.evaluate((who) => !!window.__home && window.__home.account === who, who).catch(() => false));

/**
 * A NEW ACCOUNT, MADE WITH A SECRET KEY. `page` is at the network's sign-in page (or on its way there). The person
 * chooses the first way to sign up, names the account on the invitation's page, and presses "Other options" under
 * its button: the vault's window opens and asks for the key. They go on in that window, which ends in Home as the
 * account; it is returned (the invitation's page is closed). `did`: what was pressed, in order.
 */
export const signUpWithSecretKey = async ({ page, context, root, name, secret, touch = false, ms = 120000 }) => {
    const did = [];
    const end = Date.now() + ms;
    const seen = (locator, what) => pressSeen(page, locator, what, { touch });
    let started, approved, how, named, typed, invite, said;
    while (!(named && typed && (await atHomeAs(page, root, name)))) {
        if (Date.now() > end) throw new Error(`the sign-up did not end in Home as ${name} (did: ${did.join(", ") || "nothing"}); the window is at ${page.url().slice(0, 120)}: "${(await words(page)).slice(0, 240)}"`);
        const h = hostOf(page);
        const signup = h.startsWith("x-signup.");
        if (!started && !signup && (await visible(page, "#view-welcome:not([hidden]) #start-providers button"))) {
            await pressAs(page.locator("#start-providers button").first(), touch);
            started = true;
            did.push("chose a way to sign up");
        } else if (!approved && (await visible(page, "#login"))) {
            // (The development provider's own page: who the provider says this is.)
            await page.fill("#login", name);
            await pressAs(page.locator("#approve"), touch);
            approved = true;
        } else if (!how && signup && (await visible(page, "#providers button"))) {
            await pressAs(page.locator("#providers button").first(), touch);
            how = true;
        } else if (!named && h.startsWith("invite.") && (await visible(page, "form #handle:not([disabled])"))) {
            await page.fill("#handle", name);
            await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
            // ("Other options" is small text under the one button; it is no second button.)
            const other = page.locator("form button.other");
            if ((await other.innerText()).trim() !== "Other options") throw new Error(`under the invitation's button: "${(await other.innerText()).trim()}"`);
            invite = page;
            const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), seen(other, 'the invitation\'s "Other options"')]);
            page = vault;
            named = true;
            did.push('named the account on the invitation and pressed "Other options"; the vault\'s window opened');
        } else if (named && !typed && h.startsWith("vault.") && (await visible(page, "#sk-field"))) {
            said = await typeSecretKey(page, root, secret, { touch });
            typed = true;
            did.push(`typed the key at the vault's "${said.title}"`);
        } else if (named && h.startsWith("vault.") && /Nothing to do here/.test(await words(page))) {
            throw new Error(`the vault's page says "Nothing to do here" (did: ${did.join(", ")})`);
        } else if (named && h === `supervisor.${root}` && (await visible(page, "#view-welcome:not([hidden]) #start-name"))) {
            throw new Error(`after signing up, the person is at the sign-in page, asked to log in (did: ${did.join(", ")})`);
        }
        await page.waitForTimeout(250);
    }
    await invite?.close().catch(() => {});
    return { page, did, said };
};

/**
 * SIGNING IN TO AN ACCOUNT WITH ITS SECRET KEY. `page` is at the network's sign-in page (or on its way there). Where
 * the page lists accounts of this browser, the person takes "Log in to another account" (a listed account's own
 * row goes straight to its passkey); they type the name, press "Other options" under "Log in", and type the key
 * on the vault's page. Ends in Home as the account. `did`: what was pressed, in order.
 */
export const signInWithSecretKey = async ({ page, root, name, secret, touch = false, ms = 90000 }) => {
    const did = [];
    const end = Date.now() + ms;
    const seen = (locator, what) => pressSeen(page, locator, what, { touch });
    let another, asked, typed, said;
    let continued = 0;
    while (!(typed && (await atHomeAs(page, root, name)))) {
        if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${name} (did: ${did.join(", ") || "nothing"}); the window is at ${page.url().slice(0, 120)}: "${(await words(page)).slice(0, 240)}"`);
        const h = hostOf(page);
        const sup = h === `supervisor.${root}`;
        const elsewhere = page.locator("button", { hasText: "Log in to another account" });
        const go = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (sup && !asked && (await visible(page, "#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", name);
            const other = page.locator("#start-other");
            if ((await other.innerText()).trim() !== "Other options") throw new Error(`under "Log in": "${(await other.innerText()).trim()}"`);
            await seen(other, 'the sign-in page\'s "Other options"');
            asked = true;
            did.push('typed the name and pressed "Other options"');
        } else if (sup && !asked && !another && (await elsewhere.first().isVisible().catch(() => false))) {
            await pressAs(elsewhere.first(), touch);
            another = true;
            did.push('pressed "Log in to another account"');
        } else if (!typed && h.startsWith("vault.") && (await visible(page, "#sk-field"))) {
            said = await typeSecretKey(page, root, secret, { touch });
            typed = true;
            did.push(`typed the key at the vault's "${said.title}"`);
        } else if (!typed && h.startsWith("vault.") && (await visible(page, "#other-way"))) {
            // (The sign-in page knew who it was and sent the person on to the vault's own page, which waits for a
            // passkey: its own "Other options" is what a person with no passkey presses there.)
            await seen(page.locator("#other-way"), 'the vault page\'s "Other options"');
            asked = true;
            did.push('pressed "Other options" on the vault\'s page, which was waiting for a passkey');
        } else if (typed && sup && continued < 2 && (await go.isVisible().catch(() => false))) {
            await pressAs(go, touch);
            continued++;
            did.push(`pressed "Continue as ${name}"`);
        } else if (asked && h.startsWith("vault.") && /Nothing to do here/.test(await words(page))) {
            throw new Error(`the vault's page says "Nothing to do here" (did: ${did.join(", ")})`);
        }
        await page.waitForTimeout(250);
    }
    return { page, did, said };
};

/**
 * LOGGING IN TO AN ACCOUNT THE PAGE LISTS, BY ITS OWN ROW, WITH ITS SECRET KEY. `page` is at the network's sign-in
 * page (or on its way there), which lists `name` as one the person signed out as: "Log in as <name>". They press the
 * small "Other options" under the accounts (no second button), the row then says "Log in as <name> with a secret
 * key" and the link reads the way back; they press the row, NOTHING IS TYPED but the key, on the vault's page. Ends
 * in Home as the account. `did`: what was pressed, in order.
 */
export const logInAsWithSecretKey = async ({ page, root, name, secret, touch = false, ms = 90000 }) => {
    const did = [];
    const end = Date.now() + ms;
    const seen = (locator, what) => pressSeen(page, locator, what, { touch });
    let pressed, typed, said;
    let continued = 0;
    while (!(typed && (await atHomeAs(page, root, name)))) {
        if (Date.now() > end) throw new Error(`the log-in did not end in Home as ${name} (did: ${did.join(", ") || "nothing"}); the window is at ${page.url().slice(0, 120)}: "${(await words(page)).slice(0, 240)}"`);
        const h = hostOf(page);
        const sup = h === `supervisor.${root}`;
        const rows = page.locator("#acct-list:not([hidden]) button.si-btn");
        const go = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (sup && !pressed && (await rows.first().isVisible().catch(() => false))) {
            const labels = async () => (await rows.allInnerTexts()).map((t) => t.trim());
            const before = await labels();
            if (!before.includes(`Log in as ${name}`)) throw new Error(`the page's accounts are ${JSON.stringify(before)}: no "Log in as ${name}"`);
            const other = page.locator("#acct-other-way");
            if ((await other.innerText()).trim() !== "Other options") throw new Error(`under the accounts: "${(await other.innerText()).trim()}"`);
            // (Small text, no second button: the page's primary button is still the one row.)
            if (await other.evaluate((b) => b.classList.contains("si-btn"))) throw new Error('"Other options" under the accounts is drawn as a button');
            await seen(other, 'the accounts\' "Other options"');
            const row = page.locator("#acct-list button.si-btn", { hasText: `Log in as ${name} with a secret key` });
            await row.waitFor({ state: "visible", timeout: T });
            const after = await labels();
            if ((await other.innerText()).trim() !== "Use a passkey") throw new Error(`with the other way chosen, the link reads "${(await other.innerText()).trim()}"`);
            // (Every other row is as it was: only a row that logs in changes.)
            if (after.length !== before.length || !after.every((label, i) => label === (before[i] === `Log in as ${name}` ? `Log in as ${name} with a secret key` : before[i]))) throw new Error(`the rows went from ${JSON.stringify(before)} to ${JSON.stringify(after)}`);
            await seen(row, `"Log in as ${name} with a secret key"`);
            pressed = true;
            did.push(`pressed "Other options" under the accounts, then "Log in as ${name} with a secret key"; nothing typed`);
        } else if (sup && !pressed && (await visible(page, "#view-welcome:not([hidden]) #start-name"))) {
            throw new Error(`the sign-in page asks for a name: it does not list ${name} (did: ${did.join(", ") || "nothing"})`);
        } else if (pressed && !typed && h.startsWith("vault.") && (await visible(page, "#sk-field"))) {
            said = await typeSecretKey(page, root, secret, { touch });
            typed = true;
            did.push(`typed the key at the vault's "${said.title}"`);
        } else if (pressed && !typed && h.startsWith("vault.") && (await visible(page, "#other-way"))) {
            throw new Error("the vault's page waits for a passkey: the row's press did not carry the other way");
        } else if (typed && sup && continued < 2 && (await go.isVisible().catch(() => false))) {
            await pressAs(go, touch);
            continued++;
            did.push(`pressed "Continue as ${name}"`);
        } else if (pressed && h.startsWith("vault.") && /Nothing to do here/.test(await words(page))) {
            throw new Error(`the vault's page says "Nothing to do here" (did: ${did.join(", ")})`);
        }
        await page.waitForTimeout(250);
    }
    return { page, did, said };
};
