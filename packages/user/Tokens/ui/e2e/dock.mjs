// THE WALLET UNDER THE DOCK (gofractally/psibase#2444): someone signs up,
// opens the wallet from the dock, and the wallet's own page comes up in
// its frame through the dock's ONE supervisor: their tokens by name, live;
// a send to an account of another network is handed to the bridge by a
// plain link; and the terminal's wallet screen, in the Terminal app.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node dock.mjs <port>
//
// Run from a directory that holds node_modules/playwright-core (the dock's
// own helpers are used as they are: Home/ui/e2e/lib.mjs). As a browser
// that keeps a framed origin's storage apart for each top-level page
// (Safari's rule and Firefox's), with Vault/e2e/partitioned.mjs:
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 node --import <…>/partitioned.mjs dock.mjs <port>
import { NETWORK_TOKEN, WELCOME, namesNetworkToken } from "./welcome.mjs";
import { HOME, T, carryOn, check, done, dockState, frameOf, person, rand, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";

const A = `dw${rand()}`;
const p = await person();
const { page } = p;
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});
const atHome = (who) => async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === who;

/**
 * Opens `app` from the dock and waits until `up` holds in its frame (the dock walk's own helper, Home/ui/e2e/home.mjs).
 * THE DOCK'S NOTE FIRST: an app that is not open as this account is not "up", whatever its page shows behind the
 * note; the note is answered once, and only then is the page looked at.
 */
/**
 * WHERE A PERSON PRESSES A THING: its middle, once it is at rest, if it is IN VIEW (drawn, whole inside the window,
 * and on top at its middle); else why it is not. Looked at for 3 s: a menu that was closed fades over what is under it.
 */
const inView = async (selector) => {
    for (const end = Date.now() + 3000; ; await page.waitForTimeout(100)) {
        const at = await page.evaluate(async (selector) => {
            const node = document.querySelector(selector);
            if (!node) return { why: "it is not in the page" };
            let box = node.getBoundingClientRect();
            for (let still = 0, n = 0; still < 2 && n < 120; n += 1) {
                await new Promise((drawn) => (requestAnimationFrame(drawn), setTimeout(drawn, 100)));
                const now = node.getBoundingClientRect();
                still = now.left === box.left && now.top === box.top && now.width === box.width && now.height === box.height ? still + 1 : 0;
                box = now;
            }
            if (!box.width || !box.height) return { why: "it is not drawn" };
            if (box.left < 0 || box.top < 0 || box.right > innerWidth || box.bottom > innerHeight) return { why: `it is not whole inside the window (${Math.round(box.left)} to ${Math.round(box.right)} of ${innerWidth} across, ${Math.round(box.top)} to ${Math.round(box.bottom)} of ${innerHeight} down)` };
            const x = box.left + box.width / 2, y = box.top + box.height / 2; // prettier-ignore
            const top = document.elementFromPoint(x, y);
            return top && node.contains(top) ? { x, y } : { why: `${top ? `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}` : "nothing of the page"} is drawn over it` };
        }, selector);
        if (at.why === undefined || Date.now() > end) return at;
    }
};
/**
 * THE PERSON'S PRESS ON AN APP: its icon on the dock's home screen. The home screen is brought to the front first
 * where it is not (the store's list is up: its "‹ Home"; an app is in front: the network's button, then "Home"). The
 * icon is pressed where it is drawn and ONLY IN VIEW: one that is not (on another page of the home screen, in a
 * folder, not among the person's apps) stops the step with the reason; this walk's person has few apps and arranges
 * none. An app that is in front already, with its page in its frame, is not pressed for.
 */
const pressApp = async (app) => {
    if ((await page.evaluate(() => window.__home?.active)) === app && frameOf(page, app)) return;
    // (What the dock's own page shows is settled once it has read the person's apps and knows whether a welcome is theirs.)
    await page.waitForFunction(() => window.__home?.store?.read === true && window.__home.welcomeKnown !== "undecided", null, { timeout: T });
    const screen = page.locator("#launcher-root:not([hidden]) #track");
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible()) await page.click("#store-back");
    else if (!(await screen.isVisible())) {
        await page.click("#net");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    }
    await screen.waitFor({ state: "visible", timeout: T });
    const icon = `#track .slot[data-key="${app}"] .launch`;
    await page.waitForSelector(icon, { state: "attached", timeout: T });
    const at = await inView(icon);
    check(at.why === undefined, `the icon of ${app} is not in view on the home screen: ${at.why}`);
    await page.mouse.click(at.x, at.y);
};
/**
 * THE DOCK OPENS ONLY AN ACCOUNT'S OWN APPS: one that is not among them yet is added first, from the store's list
 * behind the App Store's icon on the dock's home screen ("Add"), as a person adds it (Bridge/ui/e2e/bridge.mjs, `addToDock`). Whether it was added.
 */
const addToDock = async (app) => {
    await page.waitForFunction(() => window.__home?.store?.read === true, null, { timeout: T });
    // (The account's apps, as the dock holds the store's word of them: the icons of its home screen, drawn or not.)
    if (await page.evaluate((app) => window.__home.store.apps.includes(app), app)) return false;
    await page.click("#net");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
    // (The store's list stays up where it was left; where it is not, the App Store's icon brings it.)
    if (!(await page.locator("#store-screen:not([hidden])").isVisible())) await page.locator('#track .slot[data-key="appstore"] .launch').click({ timeout: T });
    await page.waitForSelector("#store-screen:not([hidden])", { timeout: T });
    const add = page.locator(`#store-screen [data-add="${app}"]`);
    await page.waitForSelector(`#store-screen [data-store-app="${app}"]`, { timeout: T }).catch(() => {});
    if (!(await add.count())) throw new Error(`${app} is neither among ${A}'s apps nor in the store's list behind the App Store's icon`);
    await add.first().click();
    // (Added: its row in the store's list says "Open" where it said "Add". Its icon stands on the home screen behind the list.)
    await page.waitForSelector(`#store-screen [data-store-app="${app}"] a.app-open[data-open="${app}"]`, { timeout: T });
    return true;
};
const open = async (app, up) => {
    await pressApp(app);
    const end = Date.now() + T;
    let asked = "nothing was asked";
    for (;;) {
        const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
        if (new URL(page.url()).host === `home.${root}` && (await connect.isVisible().catch(() => false))) {
            asked = `the dock said "${(await page.locator("#note").innerText()).replace(/\s+/g, " ").slice(0, 80)}"`;
            await connect.click();
            await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}`, 60000);
        } else {
            const f = frameOf(page, app);
            if (f && new URL(page.url()).host === `home.${root}` && (await f.evaluate(up).catch(() => false)) && !(await page.locator("#note:not([hidden])").isVisible().catch(() => false))) return asked;
        }
        if (Date.now() > end) throw new Error(`${app} did not come up in its frame`);
        await page.waitForTimeout(150);
    }
};

await step(p, `${A} signs up and the dock opens as ${A}`, async () => {
    await signUpAtWww(p, A);
    await page.goto(`${HOME}/`);
    const entered = atHome(A);
    const quiet = await carryOn(p, A, entered, 20000).then(() => true, () => false);
    if (!quiet) {
        await page.waitForSelector('#welcome:not([hidden]) [data-do="sign-in"]', { timeout: T });
        await page.click('#welcome:not([hidden]) [data-do="sign-in"]');
        await carryOn(p, A, entered, 90000);
    }
    // The dock is A's: its bar has the network's button, behind which the apps are.
    await page.waitForSelector("#net", { timeout: T });
    if (!(await entered())) throw new Error(`the dock is not open as ${A}`);
    return quiet ? "entered by itself" : "after pressing Sign in";
});

await step(p, "the wallet, from the dock: its own page in a frame, the account's network token by its label and what waits, live, with no supervisor frame of its own and no chrome the dock draws", async () => {
    const asked = await open("tokens", () => !!document.querySelector('[data-testid="token-name"]'));
    const f = frameOf(page, "tokens");
    await f.locator('[data-testid="token-name"]', { hasText: NETWORK_TOKEN }).first().waitFor({ timeout: T });
    await f.locator('[role="status"]', { hasText: /^Live$/ }).waitFor({ timeout: T });
    // The invite's gift is the account's own (the sign-up accepted the token and took it: gofractally/psibase#2532):
    // 100.0000 on the token's row, and nothing waits.
    const row = f.locator('[data-testid="token-row"]', { has: f.locator('[data-testid="token-name"]', { hasText: NETWORK_TOKEN }) }).first();
    await row.locator('[data-testid="token-amount"]').getByText(WELCOME, { exact: true }).waitFor({ timeout: T });
    check(!(await row.locator('[data-testid="token-waiting"]').count()), "the token's row says something waits");
    check(!(await f.getByText(/waiting from @genesis/).count()), "the wallet says a payment waits from genesis");
    // WHOSE SUPERVISOR: the dock's one. The wallet's page makes none.
    const own = page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url() || "about:blank").host.split(".")[0]);
    check(!own.includes("supervisor"), `the wallet's page made frames of its own: ${own.join(", ")}`);
    // The home link and the account menu are the dock's to draw.
    const chrome = await f.locator("[data-dock-hide]").evaluateAll((els) => els.filter((e) => e.offsetParent !== null).length);
    check(chrome === 0, `${chrome} piece(s) of chrome the dock draws are still shown in the frame`);
    check((await dockState(page)).active === "tokens" && new URL(page.url()).host === `home.${root}`, "the wallet is not in front in the dock");
    await shot("dock-wallet");
    return `${asked}; frames of the wallet's page: ${own.join(", ") || "none"}`;
});

await step(p, "in the frame, the Issue page asks a new token's name and shows it in small letters as it is typed", async () => {
    const f = frameOf(page, "tokens");
    await f.getByRole("link", { name: "Issue" }).first().click();
    await f.locator("#create-name").fill("Gold");
    const shown = await f.locator("#create-name").inputValue();
    if (shown !== "gold") throw new Error(`the name field shows ${shown}, not gold`);
    await f.locator('[data-testid="create-name-hint"]').getByText("This cannot be changed later.").waitFor({ timeout: T });
    await shot("dock-wallet-issue");
    return "the create form takes the name gold, in small letters, and says it is for good";
});

/** Answers the dock's own question ("<App> has not been opened as <account> on this device yet"), if it is asking. */
const answerDock = async () => {
    const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
    if (!(new URL(page.url()).host === `home.${root}` && (await connect.isVisible().catch(() => false)))) return false;
    await connect.click();
    await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}`, 60000);
    return true;
};
/** Does `flow` in the wallet's frame; where the dock put its question in the way, answers it and does the flow again. */
const inWallet = async (flow) => {
    for (let attempt = 0; ; attempt++) {
        try {
            // (The wallet in front, whatever was: opened from the dock like any app.)
            if ((await dockState(page).catch(() => ({}))).active !== "tokens" || !frameOf(page, "tokens")) await open("tokens", () => !!document.querySelector("main"));
            return await flow(frameOf(page, "tokens"));
        } catch (e) {
            if (attempt >= 3 || !(await answerDock())) throw e;
            await page.waitForFunction(() => window.__home?.active === "tokens", null, { timeout: T }).catch(() => undefined);
        }
    }
};
const SHORT = 15000;

await step(p, "in the frame, the network token's own screen: the balance is 100.0000, and the person is asked to accept nothing and claim nothing", async () => {
    return inWallet(async (f) => {
        await f.getByRole("link", { name: "Wallet" }).first().click({ timeout: SHORT });
        await f.locator('[data-testid="token-name"]', { hasText: NETWORK_TOKEN }).first().click({ timeout: SHORT });
        await f.locator('[data-testid="token-balance"]').getByText(WELCOME, { exact: true }).waitFor({ timeout: T / 2 });
        check(!(await f.locator('[data-testid="accept-token"]').count()), "the wallet asks the new account to accept the network's token");
        check(!(await f.locator('[data-testid="waiting-to-claim"]').count()), "the wallet says something waits to be claimed");
        await shot("dock-wallet-claimed");
        return `${WELCOME} ${NETWORK_TOKEN} in the balance`;
    });
}, false);

await step(p, "in the frame, a send to bob@other-net.example is handed to the bridge: the wallet says who and where, and its button is a plain link that the dock follows to the Bridge app with who, which token and how much; the top page does not navigate for it", async () => {
    // (The Bridge among the account's apps first: the dock opens no app for another that the account has not added.)
    const added = await addToDock("bridge");
    const said = await inWallet(async (f) => {
        await f.getByRole("link", { name: "Send" }).first().click({ timeout: SHORT });
        await f.locator("#send-to").fill("bob@other-net.example", { timeout: SHORT });
        await f.locator("#send-amount").fill("10", { timeout: SHORT });
        const words = (await f.locator('[data-testid="send-other-network"]').innerText({ timeout: SHORT })).replace(/\s+/g, " ").trim();
        check(/bob is on another network, other-net\.example\. The bridge takes it there\./.test(words), `the wallet says: ${words}`);
        const link = f.locator('[data-testid="send-continue-bridge"]');
        const href = await link.getAttribute("href", { timeout: SHORT });
        const to = new URL(href);
        check(to.host === `bridge.${root}` && to.pathname === "/" && to.searchParams.get("to") === "bob@other-net.example" && to.searchParams.get("token") === "1" && to.searchParams.get("amount") === "10.0000", `the link is ${href}`);
        check(!(await f.locator("#send-memo").count()), "the memo is still offered for a send the bridge makes");
        await shot("dock-wallet-send-elsewhere");
        // What the wallet's frame asks of the dock for that press is heard at the dock's page.
        await page.evaluate(() => {
            window.__asked = [];
            window.addEventListener("message", (e) => {
                if (e.data && e.data.dock === 1 && (e.data.type === "open-app" || e.data.type === "open-link")) window.__asked.push({ type: e.data.type, app: e.data.app, path: e.data.path, href: e.data.href });
            });
        });
        await link.click({ timeout: SHORT });
        return words;
    });
    // No page navigated: the frame asked the dock for the Bridge app at that address, and the dock shows it
    // (asking once whether it may be opened as this account). What the bridge's page does with the address is its own.
    const end = Date.now() + T;
    let asked = false;
    let heard;
    for (;;) {
        heard = (await page.evaluate(() => window.__asked ?? []).catch(() => []))[0] ?? heard;
        const state = await dockState(page).catch(() => ({}));
        if (heard && state.active === "bridge" && frameOf(page, "bridge")) break;
        if (await answerDock()) asked = true;
        if (Date.now() > end) throw new Error(`the dock did not open the bridge: asked ${JSON.stringify(heard)}, active ${state.active}, the dock's page ${page.url()}`);
        await page.waitForTimeout(200);
    }
    check(heard.type === "open-app" && heard.app === "bridge", `the frame asked the dock for ${JSON.stringify(heard)}`);
    const want = new URLSearchParams(heard.path.replace(/^\/\?/, ""));
    check(heard.path.startsWith("/?") && want.get("to") === "bob@other-net.example" && want.get("token") === "1" && want.get("amount") === "10.0000", `the address asked for is ${heard.path}`);
    check(new URL(page.url()).host === `home.${root}`, "the top page is not the dock's");
    await shot("dock-bridge-from-wallet");
    return `${added ? "the Bridge was added from the store's list first; " : ""}the wallet said: "${said}"; the frame asked the dock to open bridge at ${heard.path}; ${asked ? "the dock asked once to open Bridge as the account; " : ""}Bridge is in front`;
}, false);

// THE APPROVAL PAGE IN THE DOCK. Since the dock's one session serves every app in it (2026-12-10; common-lib
// `account`: "dock account for framed apps"), nothing enters the wallet's own host there, and a framed page takes
// the account from THE DOCK, for a load the dock itself started (the word of the load: common-lib dock.ts). So the
// page is opened here as the dock opens any page of the wallet's: at the wallet's asking, by a link to the dock's
// own address for it. (A frame put over the dock's page by anybody else gets no word; that is the step's last part.)
await step(p, "the approval page in the dock: asked for as another account than the dock's, one this device does not know, it shows one line that says who the wallet is open as and does not repeat the name from the address, nothing of a request, of a balance or of the account's figures, and offers nothing to press in a frame; asked for as the dock's account, it goes on to the request; in a frame the dock did not make it shows nothing of a request whichever account is named", async () => {
    // (A name no device knows: it is in no account's list of connected ones, and the page must not repeat it:
    // gofractally/psibase#3337. An account from the address is named only where this device knows it.)
    const other = `zz${rand()}`;
    const request = "ab".repeat(16);
    const SAYS = /The wallet is open as|This request is not known|not known here/;
    const approvalOf = (user) => page.frames().find((x) => x.parentFrame() === page.mainFrame() && new URL(x.url() || "about:blank").host === `tokens.${root}` && x.url().includes("/approve.html") && x.url().includes(`user=${user}`));
    const said = async (user, what) => {
        const end = Date.now() + T;
        for (;;) {
            const f = approvalOf(user);
            const text = f ? (await f.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim() : "";
            if (f && SAYS.test(text)) return { f, text };
            if (Date.now() > end) throw new Error(`the approval page ${what}, asked for as ${user}, shows: ${text.slice(0, 200) || "(no such frame)"}; the dock's page is ${page.url()}`);
            await page.waitForTimeout(200);
        }
    };
    /**
     * The dock shows the wallet's approval page, at the wallet's asking: a link in the wallet's page to the dock's
     * own address for it, pressed (the library hands such a link to the dock, which loads the place in the
     * wallet's frame: a load the dock started, so the page is given the dock's word and the dock's account).
     */
    const inTheDock = async (user) => {
        if ((await dockState(page)).active !== "tokens" || !frameOf(page, "tokens")) await open("tokens", () => !!document.querySelector("main, #other, #wait, #decide"));
        const f = frameOf(page, "tokens");
        await f.evaluate(
            ([href]) => {
                document.getElementById("probe-link")?.remove();
                const link = document.createElement("a");
                link.id = "probe-link";
                link.href = href;
                link.textContent = "the approval page";
                link.style.cssText = "position:fixed;left:8px;top:8px;z-index:99999;background:#fff;padding:4px";
                document.body.append(link);
            },
            [`${HOME}/@tokens/approve.html?${new URLSearchParams({ request, user })}`],
        );
        await f.locator("#probe-link").click();
        return said(user, "the dock opened");
    };
    const nothingOfARequest = (shown, where) => {
        check(!/100\.0000|Approve|Decline|balance/i.test(shown) && !namesNetworkToken(shown), `${where}, the page shows more than the one line: ${shown}`);
    };
    // As ANOTHER account than the dock's.
    const wrong = await inTheDock(other);
    check(wrong.text.includes(`The wallet is open as @${A} here.`), `the page says: ${wrong.text}`);
    check(!wrong.text.includes(other), `the page repeats a name this device does not know (${other}) from its address: ${wrong.text}`);
    nothingOfARequest(wrong.text, "asked for as another account");
    const buttons = await wrong.f.locator("button:visible").count();
    check(buttons === 0, `${buttons} button(s) are offered in the frame`);
    await shot("dock-approval-other-account");
    // As the dock's account: the page goes on and asks the plugin, which knows no such request.
    const right = await inTheDock(A);
    check(!right.text.includes("The wallet is open as"), `asked for as the dock's account, the page says: ${right.text}`);
    check(/This request is not known|not known here/.test(right.text), `asked for as the dock's account, the page says: ${right.text}`);
    // A FRAME THE DOCK DID NOT MAKE (put over its page by a script) is given no word of the dock's, so it is not
    // for the dock's account: it asks the wallet's own host, which under the dock is entered as nobody (or, on a
    // device where the wallet was once opened on its own, as whoever that was). Named the dock's own account or
    // another, it draws nothing of a request and offers nothing to press.
    let stray;
    try {
        await page.evaluate(
            ([src]) => {
                document.getElementById("probe-approval")?.remove();
                const frame = document.createElement("iframe");
                frame.id = "probe-approval";
                frame.src = src;
                frame.style.cssText = "position:fixed;right:0;bottom:0;width:420px;height:420px;z-index:99999;background:#fff";
                document.body.append(frame);
            },
            [`https://tokens.${root}/approve.html?request=${request}&user=${other}&probe=1`],
        );
        const end = Date.now() + T;
        for (;;) {
            const f = page.frames().find((x) => x.parentFrame() === page.mainFrame() && x.url().includes("probe=1"));
            const text = f ? (await f.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim() : "";
            if (f && SAYS.test(text)) {
                stray = { f, text };
                break;
            }
            if (Date.now() > end) throw new Error(`the approval page in a frame the dock did not make shows: ${text.slice(0, 200)}`);
            await page.waitForTimeout(200);
        }
        check(new RegExp(`The wallet is open as (nobody|@${A}) here\\.`).test(stray.text), `in a frame the dock did not make, the page says: ${stray.text}`);
        check(!stray.text.includes(other), `in a frame the dock did not make, the page repeats a name this device does not know (${other}) from its address: ${stray.text}`);
        nothingOfARequest(stray.text, "in a frame the dock did not make");
        const pressed = await stray.f.locator("button:visible").count();
        check(pressed === 0, `${pressed} button(s) are offered in a frame the dock did not make`);
    } finally {
        // (Taken away however the step ends: left there, it covers what the next step presses.)
        await page.evaluate(() => document.getElementById("probe-approval")?.remove()).catch(() => undefined);
    }
    return `as another account: "${wrong.text}"; as the dock's account: "${right.text.slice(0, 70)}"; in a frame the dock did not make: "${stray.text}"`;
}, false);

await step(p, "the Terminal, from the dock: the wallet's text screen shows the network token by its label, and its token facts say that name and the token's number", async () => {
    const added = await addToDock("cli");
    const asked = `${added ? "the Terminal was added from the store's list first; " : ""}${await open("cli", () => window.__cli?.ready === true)}`;
    const f = frameOf(page, "cli");
    const screen = () => f.evaluate(() => window.__cli?.text() ?? "");
    const until = async (ok, why) => {
        const end = Date.now() + T;
        for (;;) {
            const text = await screen().catch(() => "");
            if (ok(text)) return text;
            if (Date.now() > end) throw new Error(`the terminal does not show ${why}:\n${text}`);
            await page.waitForTimeout(150);
        }
    };
    const landing = await until((t) => t.split("\n")[0].includes(A) && /Wallet/.test(t), "its landing screen as this account");
    const card = /(\d)\s+Wallet/.exec(landing)?.[1];
    check(card, `no card for the wallet on the landing screen:\n${landing}`);
    await f.locator("#terminal").click();
    await page.keyboard.press(card);
    const wallet = await until((t) => t.split("\n")[0].includes("clpsi  tokens") && namesNetworkToken(t.split("\n").slice(1).join("\n")), `the wallet's screen with ${NETWORK_TOKEN}`);
    // The token's own screen, headed by its label, and its facts under i: its name and number.
    // (A line of the facts' box, without the box's own sides.)
    const inBox = (line) => line.replace(/[\u2500-\u257f|]/g, " ").trim().replace(/\s+/g, " ");
    const named = (line) => /^name \S+ \(token #\d+\)$/.test(inBox(line)) && inBox(line).startsWith(`name ${NETWORK_TOKEN} (token #`);
    await page.keyboard.press("Enter");
    await until((t) => t.split("\n").some((l) => l.trim() === NETWORK_TOKEN), `the token's screen headed ${NETWORK_TOKEN}`);
    await page.keyboard.press("i");
    const facts = await until((t) => t.split("\n").some(named), "the token's facts with its name");
    await shot("dock-terminal-wallet");
    await page.keyboard.press("Escape");
    return `${asked}; the facts say: "${inBox(facts.split("\n").find(named))}"; first line of the wallet: ${wallet.split("\n")[0].trim().slice(0, 60)}`;
}, false);

await done();
