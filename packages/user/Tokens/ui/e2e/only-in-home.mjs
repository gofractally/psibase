// only-in-home.mjs: THE WALLET IS USED IN HOME, NEVER AT ITS OWN ADDRESS (gofractally/psibase#2892), at a desk's
// width and at a phone's. One new account:
//
//   1. a person who is signed in types the Wallet's own address with a path, a query and something after `#`: the
//      tab ends at Home with the Wallet open at that same place, and the Wallet's page there shows that place;
//   2. on the way the Wallet's own document, as the top of the tab, DREW NOTHING, made no frame and asked nobody
//      (or was never loaded there at all, where the host itself sends the tab on: the step says which it saw);
//   3. A PHONE'S WIDTH: the Wallet's address with nothing after it ends at Home with the Wallet at its first page,
//      and nothing is wider than the window;
//   4. A LINK FROM THE WALLET TO ANOTHER APP (a payment request of that app's, declined: the page's one link back to
//      the app's own site): the Wallet's page moves nobody, the press is handed to Home, and Home shows that app at
//      the place the link names, in the same tab;
//   5. THE QUESTION'S SHEET (`/approve.html`), its own address typed: Home shows a sheet over the app that asked,
//      and a sheet is not a place in the Wallet. The tab ends at Home with the Wallet's FRONT PAGE and nothing of
//      the request in any address; at the top of the tab the sheet changed nothing of its page (what its file
//      shows before any line of it runs is all there was), made no frame and asked nobody; and Home does not keep
//      the sheet as the Wallet's place;
//   6. somebody who is NOT signed in types the Wallet's address: no page of the Wallet is drawn for them there;
//   7. after "Sign out" in Home, the Wallet's own address names nobody (gofractally/psibase#2831's open half, as
//      far as the page goes: it does not draw there; the session at the Wallet's host is the host's);
//   8. nothing was said in error on the page's console.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node only-in-home.mjs <port>
//
// Run from a directory that holds node_modules/playwright-core, with the dock walk's helpers beside it
// (Home/ui/e2e/lib.mjs). NOT WALKED HERE: what the entry does call by call (src/main.test.tsx plays that); the
// Wallet's own pages in Home (the other walks of this folder); Safari.
import { T, check, dockState, done, needsNewAccounts, originOf, person, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { kindOf, readableName } from "./names.mjs";

const DESK = { width: 1280, height: 900 };
const PHONE = { width: 390, height: 844 };
const A = readableName("oh");
const APP = originOf("tokens");
const HOME = originOf("home");

await needsNewAccounts("only-in-home.mjs");
console.log(`only-in-home.mjs on ${root}: ${kindOf(A)}`);

const errors = [];
/**
 * WHAT THE WALLET'S OWN DOCUMENT DID AS THE TOP OF A TAB, said by the document itself from before its first line
 * ran: that it was loaded there, anything added under `#root` (drawn), anything of its body shown, hidden or
 * otherwise changed by a script (an attribute of an element under `<body>`: the question's sheet is drawn that
 * way, its parts being in its file; the file's own reading makes no such change), any frame made. And what it
 * asked: every request of the kinds a page asks with, made while it was the tab's document.
 */
const watch = async (p, which) => {
    const seen = { loaded: 0, drew: [], frames: 0, asked: [] };
    await p.context.exposeBinding("__walkSaw", (_source, what, more) => {
        if (what === "loaded") seen.loaded++;
        if (what === "drew") seen.drew.push(more);
        if (what === "frame") seen.frames++;
    });
    await p.context.addInitScript(() => {
        if (window.top !== window) return;
        // (`/common/...` at an app's host is the node's own page, on the way in: not the Wallet's.)
        if (!location.host.startsWith("tokens.") || location.pathname.startsWith("/common/")) return;
        const say = (what, more) => window.__walkSaw?.(what, more);
        say("loaded");
        new MutationObserver((records) => {
            for (const record of records)
                if (record.type === "attributes") {
                    if (record.target.closest?.("body")) say("drew", `${record.target.id || record.target.tagName}[${record.attributeName}]`);
                } else
                    for (const node of record.addedNodes) {
                        if (node.nodeType !== 1) continue;
                        if (node.tagName === "IFRAME" || node.querySelector?.("iframe")) say("frame");
                        if (node.closest?.("#root") && node.id !== "root") say("drew", node.tagName);
                    }
        }).observe(document, { childList: true, attributes: true, subtree: true });
    });
    const tab = p.page;
    const walletIsTop = () => {
        try {
            const at = new URL(tab.mainFrame().url());
            return at.host === `tokens.${root}` && !at.pathname.startsWith("/common/");
        } catch {
            return false;
        }
    };
    tab.on("request", (request) => {
        try {
            if (request.frame() === tab.mainFrame() && walletIsTop() && ["fetch", "xhr", "eventsource", "websocket"].includes(request.resourceType())) seen.asked.push(request.url());
        } catch {
            // (A request of no frame: not the page's.)
        }
    });
    tab.on("websocket", (socket) => walletIsTop() && seen.asked.push(socket.url()));
    tab.on("pageerror", (e) => errors.push(`${which}: [pageerror] ${e.message.slice(0, 200)}`));
    tab.on("console", (m) => m.type() === "error" && errors.push(`${which}: [console.error] ${m.text().slice(0, 200)}`));
    return seen;
};
const quiet = (seen) => {
    check(seen.drew.length === 0, `at its own address the Wallet's page drew: ${seen.drew.slice(0, 8).join(", ")}`);
    check(seen.frames === 0, `at its own address the Wallet's page made ${seen.frames} frame(s)`);
    check(seen.asked.length === 0, `at its own address the Wallet's page asked: ${seen.asked.slice(0, 4).join(", ")}`);
    return seen.loaded ? `the Wallet's own document was the top of the tab ${seen.loaded} time(s): it drew nothing, made no frame and asked nobody` : "the Wallet's own document was never the top of the tab (the host sent the tab on)";
};
const until = async (what, held, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const said = await held();
        if (said === true) return;
        if (Date.now() > end) throw new Error(`${what}: ${said}`);
        await new Promise((r) => setTimeout(r, 150));
    }
};
const noWider = async (target, what) => {
    const { wide, window: w } = await target.evaluate(() => ({ wide: document.documentElement.scrollWidth, window: window.innerWidth }));
    check(wide <= w, `${what} is ${wide} wide in a window of ${w}`);
};

const p = await person(DESK);
const { page } = p;
const seen = await watch(p, A);
const wallet = appIn(page, "tokens", root);

await step(p, `${A} signs up, and is in Home`, async () => {
    await signUpAtWww(p, A);
    check(new URL(page.url()).host === `home.${root}`, `the sign-up ended at ${page.url()}`);
});

await step(p, "the Wallet's own address typed, with a path, a query and something after #: the tab ends at Home with the Wallet open at that same place", async () => {
    const typed = "/history?kind=2&memo=two+words#here";
    await page.goto(`${APP}${typed}`).catch(() => {});
    const want = `${HOME}/@tokens${typed}`;
    await until("the tab's address", () => page.url() === want || `at ${page.url()}, not ${want}`);
    await until("the Wallet in Home's frame", () => wallet.where() === "home" || `the Wallet is ${wallet.where() ?? "not in this tab"}`);
    await until("the Wallet's own place", () => {
        const at = wallet.at();
        return (at && `${at.pathname}${at.search}${at.hash}` === typed) || `the Wallet is at ${at?.href}`;
    });
    await wallet.locator("main").getByText("Every token, newest first").waitFor({ timeout: T });
    const dock = await dockState(page);
    check(dock.account === A, `Home is entered as ${dock.account}`);
    check(dock.active === "tokens", `Home shows ${dock.active}`);
    check(dock.routes.tokens === typed, `Home has the Wallet at ${dock.routes.tokens}`);
    // In Home the Wallet draws no bar of its own: Home's is the only one.
    check((await wallet.locator("header").count()) === 0, "the Wallet draws a header of its own inside Home");
    await noWider(page, "Home");
    await noWider(wallet.view(), "the Wallet's page");
    await page.screenshot({ path: `${shots}/desk-typed.png` });
    return `${APP}${typed} → ${page.url()}`;
});

await step(p, "on the way, the Wallet's own document drew nothing, made no frame and asked nobody", async () => quiet(seen));

await step(p, "A PHONE'S WIDTH: the Wallet's address with nothing after it ends at Home with the Wallet at its first page, nothing wider than the window", async () => {
    await page.setViewportSize(PHONE);
    seen.loaded = 0;
    await page.goto(`${APP}/`).catch(() => {});
    await until("the tab's address", () => page.url() === `${HOME}/@tokens/` || `at ${page.url()}`);
    await until("the Wallet's own place", () => wallet.at()?.pathname === "/" || `the Wallet is at ${wallet.at()?.href}`);
    await wallet.locator("main").getByText("100.0000").first().waitFor({ timeout: T });
    check((await dockState(page)).active === "tokens", "Home does not show the Wallet");
    await noWider(page, "Home");
    await noWider(wallet.view(), "the Wallet's page");
    await page.screenshot({ path: `${shots}/phone-typed.png` });
    // And a place inside the Wallet, typed at this width.
    await page.goto(`${APP}/settings`).catch(() => {});
    await until("the tab's address", () => page.url() === `${HOME}/@tokens/settings` || `at ${page.url()}`);
    await until("the Wallet's own place", () => wallet.at()?.pathname === "/settings" || `the Wallet is at ${wallet.at()?.href}`);
    await noWider(wallet.view(), "the Wallet's settings");
    await page.screenshot({ path: `${shots}/phone-typed-settings.png` });
    await page.setViewportSize(DESK);
    return quiet(seen);
});

// The app that asks to be paid, and is gone back to: one Home shows to everybody (a newcomer's welcome leads to it).
const OTHER = "profiles";
await step(p, `A LINK FROM THE WALLET TO ANOTHER APP: ${OTHER} asks to be paid and ${A} declines, which is the page's one link back to ${OTHER}'s own site. The Wallet's page moves nobody: Home shows ${OTHER} at the place the link names, in the same tab`, async () => {
    const back = `${originOf(OTHER)}/?from=wallet`;
    await page.goto(`${APP}/invoice?to=${OTHER}&token=1&amount=0.0001&memo=walk&return=${encodeURIComponent(back)}`).catch(() => {});
    await until("the Wallet's own place", () => (wallet.where() === "home" && wallet.at()?.pathname === "/invoice") || `the Wallet is ${wallet.where() ?? "not shown"} at ${wallet.at()?.href}`);
    const no = wallet.locator('main [data-testid="invoice-decline"]');
    await no.waitFor({ timeout: T });
    // A plain anchor that names no window: what the library hears in a frame and hands to Home.
    const is = await no.evaluate((el) => ({ tag: el.tagName, href: el.getAttribute("href"), target: el.getAttribute("target") }));
    check(is.tag === "A" && is.href === `${back}&status=declined` && !is.target, `Decline is ${JSON.stringify(is)}`);
    const tabs = p.context.pages().length;
    let left = "";
    const leaving = (frame) => frame === page.mainFrame() && new URL(frame.url()).host !== `home.${root}` && (left = frame.url());
    page.on("framenavigated", leaving);
    await no.click();
    const other = appIn(page, OTHER, root);
    await until(`${OTHER} in Home at the place the link names`, () => {
        const at = other.at();
        return (other.where() === "home" && at?.pathname === "/" && at.searchParams.get("from") === "wallet" && at.searchParams.get("status") === "declined") || `${OTHER} is ${other.where() ?? "not shown"}${at ? ` at ${at.href}` : ""}; the tab is at ${page.url()}`;
    });
    await until("Home's own word of what it shows", async () => (await dockState(page)).active === OTHER || `Home shows ${(await dockState(page)).active}`);
    page.off("framenavigated", leaving);
    check(!left, `the tab left Home for ${left}`);
    check(new URL(page.url()).host === `home.${root}`, `the tab is at ${page.url()}`);
    check(p.context.pages().length === tabs, `${p.context.pages().length - tabs} tab(s) were opened`);
    await page.screenshot({ path: `${shots}/link-to-another-app.png` });
    return `${is.href} → ${page.url()}`;
});

await step(p, "THE QUESTION'S SHEET, its own address typed: the tab ends at Home with the Wallet's front page and nothing of the request in any address; at its own address the sheet changed nothing of its page, made no frame and asked nobody", async () => {
    seen.loaded = 0;
    // (An id of the right form that the Wallet's plugin never stored, and the account the tab is entered as.)
    const request = "5e".repeat(16);
    await page.goto(`${APP}/approve.html?request=${request}&user=${A}#asked`).catch(() => {});
    const want = `${HOME}/@tokens/`;
    await until("the tab's address", () => page.url() === want || `at ${page.url()}, not ${want}`);
    await until("the Wallet's own place", () => (wallet.where() === "home" && wallet.at()?.pathname === "/" && !wallet.at().search && !wallet.at().hash) || `the Wallet is ${wallet.where() ?? "not shown"} at ${wallet.at()?.href}`);
    await wallet.locator("main").getByText("100.0000").first().waitFor({ timeout: T });
    // No frame of Home's page is the sheet, and Home has not kept the sheet as the Wallet's place.
    const sheets = page.frames().filter((f) => !f.isDetached() && f.url().includes("/approve.html"));
    check(sheets.length === 0, `a sheet is in the tab: ${sheets.map((f) => f.url()).join(", ")}`);
    const dock = await dockState(page);
    check(dock.active === "tokens", `Home shows ${dock.active}`);
    check(dock.routes.tokens === "/", `Home has the Wallet at ${dock.routes.tokens}`);
    check(!page.url().includes(request) && !JSON.stringify(dock.routes).includes(request), `the request's id is kept: ${page.url()} ${JSON.stringify(dock.routes)}`);
    await page.screenshot({ path: `${shots}/sheet-typed.png` });
    return `${APP}/approve.html?request=…&user=${A}#asked → ${page.url()}; ${quiet(seen)}`;
});

const v = await person(DESK);
const seenByVisitor = await watch(v, "a visitor");
await step(v, "somebody who is not signed in types the Wallet's address: no page of the Wallet is drawn for them there", async () => {
    await v.page.goto(`${APP}/history`).catch(() => {});
    // The tab comes to rest at the network's sign-in page or at Home; never on the Wallet's host with a page drawn.
    let rest = 0;
    await until("the tab at rest", async () => {
        const host = new URL(v.page.url()).host;
        const resting = host !== `tokens.${root}` && (await v.page.evaluate(() => document.readyState === "complete").catch(() => false));
        rest = resting ? rest + 1 : 0;
        return rest >= 10 || `at ${v.page.url()}`;
    });
    const host = new URL(v.page.url()).host;
    check(host === `supervisor.${root}` || host === `home.${root}`, `a visitor ended at ${v.page.url()}`);
    await v.page.screenshot({ path: `${shots}/visitor-typed.png` });
    return `ended at ${host}; ${quiet(seenByVisitor)}`;
});
await v.context.close();

await step(p, `after "Sign out" in Home, the Wallet's own address names nobody`, async () => {
    await page.goto(`${HOME}/`).catch(() => {});
    await until("Home, signed in", async () => (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === A || `Home at ${page.url()}`);
    await page.getByRole("button", { name: new RegExp(`^Your account: ${A}`) }).click();
    await page.getByRole("button", { name: /^(Sign out|Log out)$/ }).first().click();
    await until("Home, signed out", async () => {
        const who = await page.evaluate(() => window.__home?.account).catch(() => "?");
        return !who || `Home still says ${who} at ${page.url()}`;
    }, 60000);
    seen.loaded = 0;
    await page.goto(`${APP}/history`).catch(() => {});
    let rest = 0;
    await until("the tab at rest", async () => {
        const host = new URL(page.url()).host;
        const resting = host !== `tokens.${root}` && (await page.evaluate(() => document.readyState === "complete").catch(() => false));
        rest = resting ? rest + 1 : 0;
        return rest >= 10 || `at ${page.url()}`;
    });
    // No page of the Wallet names the account that left: none is drawn at the Wallet's address, and none is open.
    check(wallet.where() !== "tab", `the Wallet is the tab's own page at ${page.url()}`);
    const walletSays = wallet.where() === "home" ? await wallet.locator("body").innerText() : "";
    check(!walletSays.includes(A), `the Wallet's page names ${A} after the sign-out`);
    await page.screenshot({ path: `${shots}/after-sign-out.png` });
    return `ended at ${new URL(page.url()).host}; ${quiet(seen)}`;
});

await step(p, "nothing was said in error on the page's console", async () => {
    check(errors.length === 0, errors.slice(0, 6).join(" | "));
});

await done();
